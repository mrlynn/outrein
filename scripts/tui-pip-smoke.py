#!/usr/bin/env python3
"""Verify Pip transport bytes, fallback and cleanup in isolated pseudo-terminals.
This checks protocol output; it does not pretend that a PTY renders images.
"""
import base64
import fcntl
import http.server
import importlib.util
import json
import os
from pathlib import Path
import pty
import re
import select
import sqlite3
import struct
import subprocess
import tempfile
import termios
import threading
import time

spec = importlib.util.spec_from_file_location("tui_fixture", Path(__file__).with_name("tui-smoke.py"))
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)
BINARY = fixture.BINARY


def exercise(mode, data, workspace):
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
    env = dict(os.environ)
    for key in ["TERM_PROGRAM", "KITTY_WINDOW_ID", "TMUX", "STY", "OUTREIN_TUI_PIP", "OUTREIN_TUI_REDUCE_MOTION"]:
        env.pop(key, None)
    env["TERM"] = "xterm-256color"
    args = [str(BINARY), "tui", "--model", "test", "--no-tools", "--pip", mode, "--data-dir", str(data), "--workspace", str(workspace)]
    if mode in ["kitty", "iterm"]:
        args.append("--reduce-motion")
    proc = subprocess.Popen(args, stdin=slave, stdout=slave, stderr=slave, env=env)
    output = bytearray()

    def drain(seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if select.select([master], [], [], min(0.05, max(0, deadline - time.monotonic())))[0]:
                output.extend(os.read(master, 65536))

    def wait(marker, start=0, timeout=10):
        deadline = time.monotonic() + timeout
        while marker.encode() not in output[start:] and time.monotonic() < deadline:
            drain(0.05)
            if proc.poll() is not None:
                break
        assert marker.encode() in output[start:], f"{mode}: missing {marker!r}; error={output[output.find(b'Error:'):output.find(b'Error:') + 1200]!r}; tail={output[-500:]!r}"

    try:
        wait("Outrein | test")
        if mode != "off":
            wait("Pip · idle")
        if mode == "text":
            wait("(-,-)", timeout=6)  # Native idle cadence: blink after 4.224 seconds.
        if mode in ["kitty", "iterm"]:
            start = len(output)
            drain(0.3)
            assert not output[start:], "reduced-motion idle unexpectedly repainted"
        # Typing must preserve cached sprites and every paint must hide the
        # cursor until the composer position is restored (including text mode).
        start = len(output)
        os.write(master, b"x")
        drain(0.1)
        if mode in ["kitty", "iterm"]:
            assert b"a=p," not in output[start:] and b"1337;File=" not in output[start:]
        os.write(master, b"\x15")
        drain(0.1)
        start = len(output)
        os.write(master, b"hello\r")
        if mode != "off":
            wait("Pip · thinking", start)
        wait("Hello from the terminal smoke test.", start)
        wait("Ready for the next step", start)
        if mode == "text":
            wait("(^,^)", start, timeout=2)  # Completion gesture, then settles.
        # Small layouts must stop placing images, preserve typing and still quit.
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 8, 20, 0, 0))
        drain(0.2)
        small = len(output)
        os.write(master, b"a")
        drain(0.2)
        assert b"a=p," not in output[small:] and b"1337;File=" not in output[small:]
        os.write(master, b"\x15/quit\r")
        deadline = time.monotonic() + 10
        while proc.poll() is None and time.monotonic() < deadline:
            drain(0.05)
        assert proc.poll() == 0, f"{mode}: exit failed"
        drain(0.05)
        assert termios.tcgetattr(slave) == original
        paints = re.findall(rb"\x1b\[\?2026h(.*?)\x1b\[\?2026l", output, re.S)
        assert paints, "missing synchronized paint frames"
        for paint in paints:
            assert paint.startswith(b"\x1b[?25l"), "paint began with a visible cursor"
            assert paint.endswith(b"\x1b[?25h"), "composer cursor was not restored last"
            assert b"\x1b[?25h" not in paint[:-6], "cursor exposed during paint"
        if mode == "kitty":
            packets = re.findall(rb"\x1b_G([^;]+);([A-Za-z0-9+/=]+)\x1b\\", output)
            assert len(packets) >= 2
            for header, payload in packets:
                assert b"a=t,t=d,f=100" in header and b"q=2" in header
                png = base64.b64decode(payload)
                assert png.startswith(b"\x89PNG\r\n\x1a\n")
                assert struct.unpack(">II", png[16:24]) == (32, 32)
            assert b"a=p," in output and b"C=1,q=2" in output
            assert len(re.findall(rb"a=d,d=I,i=\d+,q=2", output)) == 32
            assert b"d=A" not in output
        elif mode == "iterm":
            payloads = re.findall(rb"\x1b\]1337;File=([^:]+):([A-Za-z0-9+/=]+)\x07", output)
            assert len(payloads) >= 2
            for options, payload in payloads:
                assert b"inline=1" in options
                assert base64.b64decode(payload).startswith(b"\x89PNG\r\n\x1a\n")
        else:
            assert b"\x1b_G" not in output and b"1337;File=" not in output
            if mode == "off":
                assert b"Pip" not in output
            else:
                assert b"(o,o)" in output
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        os.close(master)
        os.close(slave)


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), fixture.Backend)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with tempfile.TemporaryDirectory(prefix="outrein-pip-") as tmp:
            data = Path(tmp) / "data"
            work = Path(tmp) / "work"
            work.mkdir()
            subprocess.run([str(BINARY), "list", "chats", "--data-dir", str(data)], check=True, capture_output=True)
            with sqlite3.connect(data / "outrein.db") as db:
                backends = [{"id": "ollama", "name": "Smoke", "kind": "ollama", "base_url": f"http://127.0.0.1:{server.server_port}", "enabled": True, "builtin": True}]
                db.execute("INSERT OR REPLACE INTO settings (key,value) VALUES (?,?)", ("backends", json.dumps(backends)))
                db.execute("INSERT OR REPLACE INTO settings (key,value) VALUES (?,?)", ("ollama_base_url", f"http://127.0.0.1:{server.server_port}"))
            for mode in ["auto", "text", "kitty", "iterm", "off"]:
                exercise(mode, data, work)
                print(f"PASS: Pip {mode}")
    finally:
        server.shutdown()


if __name__ == "__main__":
    main()
