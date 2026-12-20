#!/usr/bin/env python3
"""Isolated macOS/Unix PTY smoke test for the Outrein terminal client."""
import fcntl
import http.server
import json
import os
from pathlib import Path
import pty
import select
import sqlite3
import struct
import subprocess
import tempfile
import termios
import threading
import time

BINARY = Path(__file__).resolve().parents[1] / "src-tauri/target/debug/outrein"


class Backend(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_GET(self):
        data = {"models": [{"name": name, "size": 1000, "modified_at": "2026-12-18T00:00:00Z", "details": {}} for name in ["test", "test-two"]]} if self.path == "/api/tags" else {"models": []}
        body = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))) or b"{}")
        if self.path == "/api/chat":
            time.sleep(0.45)  # Exercise animation before any model token arrives.
            messages = request.get("messages", [])
            last_user = max((i for i, m in enumerate(messages) if m["role"] == "user"), default=-1)
            after = messages[last_user + 1:]
            if last_user >= 0 and messages[last_user].get("content") == "edit smoke" and not any(m["role"] == "tool" for m in after):
                data = {"message": {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "write_file", "arguments": {"path": "smoke.txt", "content": "approved edit"}}}]}, "done": True}
            else:
                data = {"message": {"role": "assistant", "content": "Hello from the terminal smoke test."}, "done": True}
        else:
            data = {"capabilities": ["completion", "tools"], "model_info": {"general.architecture": "llama", "llama.context_length": 4096}}
        body = (json.dumps(data) + "\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Backend)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(prefix="outrein-tui-smoke-") as tmp:
        workspace = Path(tmp) / "work"
        workspace.mkdir()
        data = Path(tmp) / "data"
        # Bootstrap the isolated store through the supported CLI.
        subprocess.run([str(BINARY), "list", "chats", "--data-dir", str(data)], check=True, capture_output=True)
        with sqlite3.connect(data / "outrein.db") as db:
            db.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)", ("ollama_base_url", f"http://127.0.0.1:{server.server_port}"))
            db.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)", ("backends", json.dumps([{"id": "ollama", "name": "Smoke Ollama", "kind": "ollama", "base_url": f"http://127.0.0.1:{server.server_port}", "enabled": True, "builtin": True}])))
        master, slave = pty.openpty()
        original = termios.tcgetattr(slave)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
        proc = subprocess.Popen([str(BINARY), "tui", "--model", "test", "--workspace", str(workspace), "--data-dir", str(data)], stdin=slave, stdout=slave, stderr=slave)
        captured = bytearray()

        def wait_for(marker, timeout=20):
            deadline = time.monotonic() + timeout
            while time.monotonic() < deadline:
                if select.select([master], [], [], 0.1)[0]:
                    captured.extend(os.read(master, 65536))
                if marker.encode() in captured:
                    return
                if proc.poll() is not None:
                    break
            raise AssertionError(f"Missing {marker!r}; process={proc.poll()}; output={captured[-3000:]!r}")

        try:
            wait_for("Outrein | test")
            os.write(master, b"helo\x1b[Dl\r")  # Insert at the cursor, not at the end.
            wait_for("Waiting for the model")
            wait_for("Hello from the terminal smoke test.")
            assert sum(frame.encode() in captured for frame in "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏") >= 2, "spinner did not animate before tokens"
            # Wait for the worker to finish before checking the idle command path.
            wait_for("Ready for the next step")
            captured.clear()
            os.write(master, b"/help\r")
            wait_for("/model KEY")
            captured.clear()
            os.write(master, b"draft\x1b[A\x1b[B\x10")  # History back/forward, then Ctrl+P.
            wait_for("Choose your model")
            wait_for("ollama::test-two")
            captured.clear()
            os.write(master, b"two")
            wait_for("1 choices")
            os.write(master, b"\r")
            wait_for("Model selected: ollama::test-two")
            wait_for("> draft")
            os.write(master, b"\x15")  # Ctrl+U clears the preserved draft.
            captured.clear()
            os.write(master, b"edit smoke\r")
            wait_for("allow once")
            assert not (workspace / "smoke.txt").exists()
            captured.clear()
            os.write(master, b"\x0f")  # Ctrl+O inspects the pending call without approving it.
            wait_for("Full tool details")
            wait_for("Arguments")
            wait_for("smoke.txt")
            os.write(master, b"\x1b")
            captured.clear()
            wait_for("Behind the work")
            os.write(master, b"\x1b")
            captured.clear()
            wait_for("allow once")
            os.write(master, b"/approve\r")
            wait_for("Staged changes:")
            assert not (workspace / "smoke.txt").exists()
            captured.clear()
            os.write(master, b"/approve\r")
            wait_for("Changeset: applied")
            assert (workspace / "smoke.txt").read_text() == "approved edit"
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 50, 0, 0))
            os.write(master, b"/quit\r")
            deadline = time.monotonic() + 10
            while proc.poll() is None and time.monotonic() < deadline:
                if select.select([master], [], [], 0.1)[0]:
                    captured.extend(os.read(master, 65536))
            assert proc.poll() == 0, f"quit failed: {captured[-3000:]!r}"
            assert termios.tcgetattr(slave) == original, "terminal attributes were not restored"
            with sqlite3.connect(data / "outrein.db") as db:
                assert db.execute("SELECT count(*) FROM messages WHERE role = 'user'").fetchone()[0] == 2
                assert db.execute("SELECT content FROM messages WHERE role = 'user' ORDER BY created_at LIMIT 1").fetchone()[0] == "hello"
                assert db.execute("SELECT count(*) FROM messages WHERE role = 'assistant'").fetchone()[0] >= 1
                conversation = db.execute("SELECT id FROM conversations LIMIT 1").fetchone()[0]
            captured.clear()
            proc = subprocess.Popen([str(BINARY), "tui", "--data-dir", str(data)], stdin=slave, stdout=slave, stderr=slave)
            wait_for("Choose your model")
            wait_for("2 choices")
            os.write(master, b"\r")
            wait_for("/help for commands")
            captured.clear()
            os.write(master, b"\x12")  # Ctrl+R session picker.
            wait_for("Pick up a conversation")
            os.write(master, conversation.encode())
            wait_for("1 choices")
            os.write(master, b"\r")
            wait_for("Hello from the terminal smoke test.")
            os.write(master, b"\x03")
            deadline = time.monotonic() + 10
            while proc.poll() is None and time.monotonic() < deadline:
                if select.select([master], [], [], 0.1)[0]:
                    captured.extend(os.read(master, 65536))
            assert proc.poll() == 0
            assert termios.tcgetattr(slave) == original
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
            os.close(master)
            os.close(slave)
            server.shutdown()
    # No TTY must fail before opening a store or contacting a provider.
    result = subprocess.run([str(BINARY), "tui", "--model", "test"], input="", text=True, capture_output=True)
    assert result.returncode == 1 and "requires a terminal" in result.stderr
    print("PASS: composer editing/history, model/session pickers, tool details, approvals, streaming, resize, persistence, and terminal cleanup")


if __name__ == "__main__":
    main()
