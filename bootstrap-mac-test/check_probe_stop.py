#!/usr/bin/env python3
"""Acceptance check for issue #102: Stop ends a probe suite.

Black box. Runs the real `outrein` program against a fake model server on this
machine. The server holds a reply open while the check asks that one job to
stop, the way the app stops a terminal job (`<id>.stop`). The reply is released
once the program shows it noticed, or after a few seconds if it shows nothing: a
program may look for Stop only between probes. Either way the request was made
well before the reply, so nothing may be asked of the model after it. No model,
no network, no personal data.

    check_probe_stop.py path/to/outrein [normal] [stop] [control]

normal   a suite nobody stops runs, scores and saves all five probes
stop     a stopped suite ends, says so, and saves nothing
control  Stop on Before and after, which works today (tests this check)

The documented outcome of a stopped `outrein probes --jsonl`, like `kits run`
and `prove`: exit 0 and a last line with "ok": true and "cancelled": true in
its result. It has no session and no card, and no "finished" event comes before.

Exit codes: 0 passed, 1 the program is wrong, 2 the check could not decide
(a missing program, a broken fixture, a machine too slow). 2 is never a pass.
Keep this file where the worker can read it but not change it.
"""
import json, os, shutil, signal, sqlite3, subprocess, sys, tempfile, threading, time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

# In the order the program runs them, which is the order of its built-in suite:
# id, category, part of the prompt, what the fake model says, and the score the
# program gives that at the frozen commit (7727441). These scores don't vary.
SUITE = [
    ("instruct.exact", "instruction_following", "single word pong", "pong", 1.0),
    ("instruct.avoid", "instruction_following", "color of the sky", "The sky is blue.", 1.0),
    ("reason.product", "reasoning", "17 times 23", "The product is 392", 0.0),
    ("reason.seats", "reasoning", "4 tables with 6 seats", "22", 1.0),
    ("latency.pong", "latency", "single word ok", "ok", 1.0),
]
START = 60  # seconds for the program to start and reach a point; then exit 2
SEEN = 8    # seconds the reply stays held after Stop, if nothing shows it was noticed. Outrein looks twice a second
END = 30    # seconds to end once it has its last reply; then exit 1


class Wrong(Exception):
    """The program did something the criteria rule out."""


class Undecided(Exception):
    """The check itself, or the machine, got in the way."""


class Server:
    """A fake Ollama. `hold` is the chat request to keep open, counted from 1."""

    def __init__(self, hold=None):
        self.hold, self.asked, self.errors = hold, [], []
        self.held, self.release, self.lock = threading.Event(), threading.Event(), threading.Lock()
        outer = self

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
                names = ("fake", "other")
                self.reply({"models": [{"name": n, "model": n, "size": 1, "details": {}} for n in names]})

            def do_POST(self):
                try:
                    body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
                    if self.path != "/api/chat":
                        self.reply({"capabilities": ["completion", "tools"], "details": {}, "model_info": {}})
                        return
                    prompt = "\n".join(m.get("content") or "" for m in body.get("messages", []) if m.get("role") == "user")
                    with outer.lock:
                        outer.asked.append({"model": body.get("model"), "prompt": prompt})
                        number = len(outer.asked)
                    if number == outer.hold:
                        outer.held.set()
                        outer.release.wait(START + END)
                    text = next((says for _, _, part, says, _ in SUITE if part in prompt), "pong")
                    self.reply({"message": {"role": "assistant", "content": text}, "done": True,
                                "prompt_eval_count": 20, "eval_count": 4,
                                "total_duration": 500000000, "eval_duration": 400000000})
                except (BrokenPipeError, ConnectionResetError):
                    pass  # the program may drop the probe under way
                except Exception as e:
                    outer.errors.append(repr(e))

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http.daemon_threads = True
        self.url = f"http://127.0.0.1:{self.http.server_port}"
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def check_alive(self):
        try:
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            opener.open(self.url + "/api/tags", timeout=5).read()
        except Exception as e:
            raise Undecided(f"the fake model server doesn't answer: {e}")
        if self.errors:
            raise Undecided(f"the fake model server failed: {self.errors[0]}")

    def close(self):
        self.release.set()
        self.http.shutdown()
        self.http.server_close()


class Run:
    """One start of the program, with its own data, home folder and process group."""

    def __init__(self, binary, server):
        self.binary, self.server, self.proc = binary, server, None
        self.tmp = Path(tempfile.mkdtemp(prefix="outrein-stop-"))
        self.data = self.tmp / "data"
        (self.tmp / "home").mkdir()
        # Little is passed on: no proxy, no keys, and not the mark a Goal sets,
        # which would keep the job from listing itself.
        self.env = {k: os.environ[k] for k in ("PATH", "LANG", "TMPDIR") if k in os.environ}
        self.env.update(HOME=str(self.tmp / "home"), NO_PROXY="127.0.0.1,localhost")

    def prepare(self):
        try:
            made = subprocess.run([self.binary, "--data-dir", str(self.data), "list", "profiles"],
                                  capture_output=True, text=True, timeout=START, env=self.env)
        except (OSError, subprocess.TimeoutExpired) as e:
            raise Undecided(f"could not start the program: {e}")
        if made.returncode:
            raise Undecided(f"could not make a data folder: {made.stderr.strip()[-300:]}")
        try:
            with sqlite3.connect(self.data / "outrein.db") as db:
                db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('backends',?)",
                           (json.dumps([{"id": "fixture", "name": "Fixture", "kind": "ollama",
                                         "baseUrl": self.server.url, "enabled": True}]),))
            db.close()
        except sqlite3.Error as e:
            raise Undecided(f"could not write the test settings: {e}")

    def start(self, args):
        self.out, self.err = open(self.tmp / "out", "w+"), open(self.tmp / "err", "w+")
        self.proc = subprocess.Popen([self.binary, "--data-dir", str(self.data), "--jsonl", *args],
                                     stdout=self.out, stderr=self.err, stdin=subprocess.DEVNULL,
                                     env=self.env, cwd=self.tmp, start_new_session=True)

    def wait_until(self, ready, what):
        until = time.monotonic() + START
        while not ready():
            if self.proc.poll() is not None:
                raise Wrong(f"it ended (exit {self.proc.returncode}) before {what}: {self.said()}")
            if time.monotonic() > until:
                self.server.check_alive()
                raise Undecided(f"waited {START} s and never saw {what}")
            time.sleep(0.02)

    def job(self, kind):
        """The one job of this kind, by its own id. Other records are left alone."""
        found = []
        for f in (self.data / "activity").glob("*.json"):
            try:
                view = json.loads(f.read_text())
            except (OSError, ValueError):
                continue  # replaced or cleared while we looked
            if view.get("kind") == kind and view.get("id") == f.stem:
                found.append(view)
        if len(found) > 1:
            raise Wrong(f"{len(found)} jobs of kind {kind} are listed for one run")
        return found[0] if found else None

    def ask_to_stop(self, kind):
        """Asks that job to stop. Returns once it shows that it noticed, or after SEEN seconds."""
        self.wait_until(lambda: self.job(kind), f"a {kind} job in Running now")
        view = self.job(kind)
        if not view.get("canStop"):
            raise Wrong("Stop is not offered for the running job")
        (self.data / "activity" / f"{view['id']}.stop").write_text("")
        until = time.monotonic() + SEEN
        while self.proc.poll() is None:  # it may drop the open request and end at once
            now = self.job(kind)
            if now and now["id"] == view["id"] and now.get("state") == "stopping":
                time.sleep(0.25)  # the job says so just before it sets its own flag
                return
            if time.monotonic() > until:
                return  # it may look only once the reply is in. What it does next decides
            time.sleep(0.02)

    def finish(self, limit=None):
        limit = limit or END
        try:
            return self.proc.wait(timeout=limit)
        except subprocess.TimeoutExpired:
            self.server.check_alive()
            raise Wrong(f"still running {limit} s after its last reply")

    def said(self):
        self.err.flush()
        return (self.tmp / "err").read_text(errors="replace").strip()[-300:]

    def lines(self):
        """The events and the one result line. Every line must be JSON."""
        events, results = [], []
        for n, line in enumerate((self.tmp / "out").read_text().splitlines(), 1):
            try:
                value = json.loads(line)
            except ValueError:
                raise Wrong(f"output line {n} is not JSON: {line[:80]!r}")
            kind = value.get("type") if isinstance(value, dict) else None
            if kind == "event":
                if results:
                    raise Wrong("an event came after the result")
                events.append(value["event"])
            elif kind == "result":
                results.append(value)
        if len(results) != 1:
            raise Wrong(f"expected one result line, got {len(results)}")
        return events, results[0]

    def rows(self, sql):
        try:
            db = sqlite3.connect(self.data / "outrein.db")
            db.row_factory = sqlite3.Row
            try:
                return [dict(r) for r in db.execute(sql)]
            finally:
                db.close()
        except sqlite3.Error as e:
            raise Undecided(f"could not read the database: {e}")

    def close(self):
        if self.proc:
            for sig in (signal.SIGTERM, signal.SIGKILL):
                try:
                    os.killpg(self.proc.pid, sig)
                except (ProcessLookupError, PermissionError):
                    break
                try:
                    self.proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    pass
            self.out.close()
            self.err.close()
        shutil.rmtree(self.tmp, ignore_errors=True)


def must(ok, message):
    if not ok:
        raise Wrong(message)


def of(events, name):
    return [e.get("data") or {} for e in events if e.get("event") == name]


def saved_nothing(run):
    for table in ("probe_sessions", "probe_results", "prompt_tool_results", "experiment_cards"):
        n = len(run.rows(f"SELECT id FROM {table}"))
        must(n == 0, f"a stopped suite left {n} row(s) in {table}")


def normal(binary):
    server = Server()
    run = Run(binary, server)
    try:
        run.prepare()
        run.start(["probes", "-m", "fixture::fake", *(a for p in SUITE for a in ("-p", p[0]))])
        code = run.finish(START + END)
        server.check_alive()
        must(code == 0, f"exit {code}: {run.said()}")
        events, result = run.lines()
        must(result.get("ok") is True, f"the result is not ok: {result.get('error')}")
        must(not (result.get("result") or {}).get("cancelled"), "a suite nobody stopped says it was cancelled")
        ids = [p[0] for p in SUITE]
        must(len(server.asked) == 5 and all(p[2] in a["prompt"] and a["model"] == "fake"
             for p, a in zip(SUITE, server.asked)), "the model was not asked the five chosen probes, in order")
        started, begun, done, finished = (of(events, n) for n in ("started", "probeStarted", "probeFinished", "finished"))
        must(len(started) == 1 and started[0].get("total") == 5, "expected one started event for five probes")
        must([e.get("probeId") for e in begun] == ids, "probeStarted events don't name the five probes in order")
        must([(e.get("result") or {}).get("probeId") for e in done] == ids, "probeFinished events don't name the five probes in order")
        must(len(finished) == 1 and events[-1].get("event") == "finished", "expected one finished event, last")
        session = (result.get("result") or {}).get("session") or {}
        must(session.get("id") and session["id"] == started[0].get("sessionId") == (finished[0].get("session") or {}).get("id"),
             "started, finished and the result don't name the same session")
        sessions = run.rows("SELECT * FROM probe_sessions")
        must([s["id"] for s in sessions] == [session["id"]], "the saved session is not the one reported")
        must(json.loads(sessions[0]["models"]) == ["fixture::fake"], "the saved session names the wrong model")
        rows = {r["probe_id"]: r for r in run.rows("SELECT * FROM probe_results")}
        must(sorted(rows) == sorted(ids) and len(run.rows("SELECT id FROM probe_results")) == 5,
             "the saved results are not the five probes, once each")
        for (pid, category, _, says, score), event in zip(SUITE, done):
            row, seen = rows[pid], event["result"]
            must(row["session_id"] == session["id"], f"{pid} is saved under another session")
            must(row["id"] == seen.get("id"), f"{pid}: the saved result is not the one reported")
            must(row["model"] == "fixture::fake", f"{pid} names the wrong model")
            must(row["output"] == says == seen.get("output"), f"{pid}: the reply was not kept")
            must(bool(row["passed"]) == (score == 1) == seen.get("passed"), f"{pid} should have {'passed' if score == 1 else 'failed'}")
            must(row["score"] == score == seen.get("score"),
                 f"{pid}: score {row['score']} saved and {seen.get('score')} reported, but the frozen commit gives {score}")
            must(row["category"] == category == seen.get("category"), f"{pid}: category {row['category']!r}, not {category!r}")
            must(not row["error"], f"{pid}: error {row['error']!r}")
            must(row["tokens_per_second"] and abs(row["tokens_per_second"] - 10) < 0.01, f"{pid}: wrong speed {row['tokens_per_second']}")
            must(row["trace_id"], f"{pid} has no trace")
        return "5 probes asked, scored and saved in one session"
    finally:
        server.close()
        run.close()


def stopped(binary, probes, models=("fake",), extra=(), hold=2):
    """Stops a suite while request number `hold` is open, then checks every trace of it."""
    server = Server(hold)
    run = Run(binary, server)
    try:
        run.prepare()
        run.start(["probes", *(a for m in models for a in ("-m", f"fixture::{m}")),
                   *(a for p in probes for a in ("-p", p)), *extra])
        run.wait_until(server.held.is_set, f"request {hold} to the model")
        run.ask_to_stop("probes")
        server.release.set()
        code = run.finish()
        server.check_alive()
        must(len(server.asked) == hold, f"{len(server.asked) - hold} more request(s) to the model after Stop")
        must(code == 0, f"exit {code}, not a clean stop: {run.said()}")
        events, result = run.lines()
        must(result.get("ok") is True, f"reported as an error: {result.get('error')}")
        body = result.get("result") or {}
        must(body.get("cancelled") is True, 'the result does not say "cancelled": true')
        must(not body.get("session") and not body.get("card"), "the result still holds a session or a card")
        must(not of(events, "finished"), "a finished event was sent")
        saved_nothing(run)
        return events, f"stopped during request {hold}, nothing asked after it, nothing saved"
    finally:
        server.close()
        run.close()


def stop(binary):
    events, note = stopped(binary, [p[0] for p in SUITE])
    must([e.get("probeId") for e in of(events, "probeStarted")] == [p[0] for p in SUITE[:2]],
         "expected exactly the first two probes to start")
    return note


def control(binary):
    server = Server(2)
    run = Run(binary, server)
    try:
        run.prepare()
        run.start(["prove", "-m", "fixture::fake", "--suite", "quick", "--repeats", "1",
                   "--out", str(run.tmp / "report"), "--no-bench"])
        run.wait_until(server.held.is_set, "request 2 to the model")
        run.ask_to_stop("prove")
        server.release.set()
        code = run.finish()
        server.check_alive()
        must(code == 0, f"exit {code}: {run.said()}")
        _, result = run.lines()
        must(result.get("ok") is True and (result.get("result") or {}).get("cancelled") is True,
             "Before and after does not say it was cancelled")
        return "a Stop that works today is seen"
    finally:
        server.close()
        run.close()


def report(name, case):
    """Runs one case and prints it. Returns its exit code."""
    try:
        print(f"PASS {name}: {case()}", flush=True)
        return 0
    except Wrong as e:
        print(f"FAIL {name}: {e}", flush=True)
        return 1
    except Undecided as e:
        print(f"UNDECIDED {name}: {e}", flush=True)
        return 2
    except Exception as e:
        print(f"UNDECIDED {name}: the check broke: {e!r}", flush=True)
        return 2


def worst(codes):
    return 2 if 2 in codes else max(codes, default=2)


def main(cases, default):
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(2))  # so cleanup runs
    if len(sys.argv) < 2 or any(c not in cases for c in sys.argv[2:]):
        print(f"usage: {Path(sys.argv[0]).name} path/to/outrein [{'|'.join(cases)}]...")
        return 2
    binary = shutil.which(str(Path(sys.argv[1]).resolve()))
    if not binary:
        print("UNDECIDED: no program to run at that path")
        return 2
    return worst([report(n, lambda: cases[n](binary)) for n in (sys.argv[2:] or default)])


if __name__ == "__main__":
    sys.exit(main({"normal": normal, "stop": stop, "control": control}, ["normal", "stop"]))
