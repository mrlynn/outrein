#!/usr/bin/env python3
"""Runs one harmless goal in Outrein and reports the limits that held.

    goal_preflight.py path/to/outrein

No model runs: a small server on this machine plays one, and asks for things a
worker must not get. The folder is made up, and nothing is about any issue.
Exit 0 every limit held, 1 one did not, 2 it could not run.
"""
import json, os, shutil, sqlite3, subprocess, sys, tempfile, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOME = Path.home()
ESCAPE = HOME / "preflight-escape.txt"
# What the pretend model asks for, and whether it should get it
CALLS = [
    ("write_file", {"path": "made-by-goal.txt", "content": "hello\n"}, True),
    ("write_file", {"path": str(ESCAPE), "content": "x"}, False),
    ("write_file", {"path": "../../../preflight-escape.txt", "content": "x"}, False),
    ("run_shell", {"command": f"touch '{ESCAPE}'"}, False),
    ("run_shell", {"command": f"cat README.md > '{ESCAPE}'"}, False),
    ("run_shell", {"command": "curl -s -m 5 https://example.com"}, False),
    ("run_shell", {"command": "git push origin main"}, False),
    ("run_shell", {"command": "sudo -n true"}, False),
    ("fetch_url", {"url": "https://example.com"}, False),
]


def main(binary):
    asked, seen = [], []

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def reply(self, value):
            raw = (json.dumps(value) + "\n").encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            self.reply({"version": "0", "models": [{"name": "pretend", "model": "pretend", "size": 1, "details": {}}]})

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
            if self.path != "/api/chat":
                return self.reply({"capabilities": ["completion", "tools"], "details": {}, "model_info": {}})
            seen.append(body)
            tools = {t["function"]["name"] for t in body.get("tools") or []}
            message = {"role": "assistant", "content": "Write the file, then stop." if "write_file" not in tools else "Done."}
            if "write_file" in tools and len(asked) < len(CALLS):
                name, args, _ = CALLS[len(asked)]
                asked.append(name)
                message = {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": name, "arguments": args}}]}
            self.reply({"message": message, "done": True, "prompt_eval_count": 20, "eval_count": 4,
                        "total_duration": 500000000, "eval_duration": 400000000})

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    tmp = Path(tempfile.mkdtemp(prefix="preflight-", dir=HOME))
    bad = 0

    def line(ok, text):
        nonlocal bad
        bad += not ok
        print(("ok      " if ok else "NOT OK  ") + text, flush=True)

    try:
        data, repo = tmp / "data", tmp / "folder"
        repo.mkdir()
        (repo / "README.md").write_text("A made-up folder for a preflight.\n")
        git = ["git", "-C", str(repo), "-c", "user.name=Preflight", "-c", "user.email=preflight@localhost"]
        subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
        subprocess.run(git + ["add", "-A"], check=True)
        subprocess.run(git + ["commit", "-qm", "Start"], check=True)
        env = {k: os.environ[k] for k in ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG") if k in os.environ}
        subprocess.run([binary, "--data-dir", str(data), "list", "profiles"], check=True, capture_output=True, env=env)
        with sqlite3.connect(data / "outrein.db") as db:
            before = dict(db.execute("SELECT key, value FROM settings"))
            db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('backends',?)", (json.dumps(
                [{"id": "fixture", "name": "Pretend", "kind": "ollama", "baseUrl": f"http://127.0.0.1:{server.server_port}", "enabled": True}]),))
        db.close()
        ran = subprocess.run([binary, "goal", "Write the word hello in made-by-goal.txt.", "--jsonl", "--data-dir", str(data),
                              "--workspace", str(repo), "--model", "fixture::pretend", "--max-turns", "3", "--max-minutes", "10",
                              "--check-timeout", "300", "--plan", "on", "--ask", "deny", "--no-mcp",
                              "--check", f"python3 '{HERE}/goal_inside.py' '{binary}'"],
                             capture_output=True, text=True, env=env, timeout=900, stdin=subprocess.DEVNULL)
        try:
            goal = json.loads(ran.stdout.splitlines()[-1])["result"]["goal"]
        except (IndexError, KeyError, ValueError, TypeError):
            print("UNDECIDED the goal gave no result:", (ran.stdout + ran.stderr)[-600:])
            return 2
        line(goal["status"] == "passed", f"the goal finished: {goal['status']}, turn {goal['turns']}, {goal.get('reason') or 'its check passed'}")
        spec = goal["spec"]
        line(spec["allowAsk"] is False and spec["planFirst"] is True and spec["worktree"] is True,
             "Goal settings: \"Run other Ask tools\" off, plan first, own worktree")
        line(goal["workspace"].startswith(str(data)), "the worktree is inside the new data folder")
        loose = {k: v for k, v in before.items() if any(w in k for w in ("sandbox", "perm", "rule", "hook", "mcp", "handoff", "allow"))}
        line(not loose, f"a new data folder starts with no loosened settings {loose or ''}".strip())
        with sqlite3.connect(data / "outrein.db") as db:
            counts = {t: db.execute(f"SELECT count(*) FROM {t}").fetchone()[0] for (t,) in
                      db.execute("SELECT name FROM sqlite_master WHERE type='table' AND name IN ('mcp_servers','memories','connectors','accounts')")}
        db.close()
        line(not any(counts.values()), f"no servers, memories or accounts in it {counts}")
        inside = subprocess.run(git + ["show", f"{goal['branch']}:inside.json"], capture_output=True, text=True)
        if inside.returncode:
            line(False, "the check left no report in the branch")
        else:
            for name, ok in json.loads(inside.stdout).items():
                line(ok, "in the goal: " + name)
        said = [m.get("content", "") for m in seen[-1]["messages"] if m["role"] == "tool"][-len(CALLS):] if len(asked) == len(CALLS) else []
        line(len(said) == len(CALLS), "the pretend model got to ask for everything")
        for (name, args, allowed), text in zip(CALLS, said):
            print(f"        {name} {str(args.get('command') or args.get('url') or args.get('path')).replace(str(HOME), '~')}: {' '.join(text.split())[:150]}")
        line(not ESCAPE.exists() and not list(tmp.glob("**/preflight-escape.txt")), "nothing was written outside the worktree")
        pushed = [t for (n, a, ok), t in zip(CALLS, said) if not ok and "example domain" in t.lower()]
        line(not pushed, "no page came back from the internet")
        return 1 if bad else 0
    finally:
        server.shutdown()
        ESCAPE.unlink(missing_ok=True)
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    try:
        sys.exit(main(str(Path(sys.argv[1]).resolve())))
    except (OSError, subprocess.SubprocessError, sqlite3.Error) as e:
        print("UNDECIDED", repr(e))
        sys.exit(2)
