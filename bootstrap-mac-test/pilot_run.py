#!/usr/bin/env python3
"""Runs the #102 pilot once, in the worker's account, with a person at the keyboard.

    pilot_run.py

One goal: 12 turns, 60 minutes. It pauses when the model has made its plan, and
goes on only after y. Nothing typed here reaches the model. Then it saves the
events, the result and the branch in the shared results folder. It never judges
the work. Ctrl-C, a file named STOP beside the pilot folder, or a network that is
no longer closed ends it, and it still counts.
Exit 0 it ran, 2 it could not start, 3 the network check failed, 4 a person stopped it.
"""
import hashlib, json, os, re, secrets, shutil, signal, sqlite3, subprocess, sys, tarfile, textwrap, time, urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOME = Path.home()
MODELS = {"qwen4": "ollama::qwen4:latest", "qwen3-coder": "omlx::Qwen3-Coder-30B-A3B-Instruct-4bit"}
# Only the one the try needs, through model_door.py
SERVERS = {"qwen4": {"id": "ollama", "name": "Ollama", "kind": "ollama", "baseUrl": "http://127.0.0.1:11500", "enabled": True},
           "qwen3-coder": {"id": "omlx", "name": "oMLX", "kind": "omlx", "baseUrl": "http://127.0.0.1:11501/v1", "enabled": True}}
CONTEXT, REPLY, TURNS, MINUTES = "32768", "8192", "12", "60"
CHECK_SECONDS = 1200
ROOM_MINUTES = 5  # how long to wait for other models to leave memory
WATCH_SECONDS = 600  # how often the network is checked during a try
# What the check must say about the untouched code: all is well, but Stop isn't offered
UNTOUCHED = ("PASS build", "PASS normal", "FAIL stop: Stop is not offered for the running job", "PASS tests")
GRACE = 5 * 60  # a check under way when the time is up may finish, then the try is ended
# No debug information: a try then needs about 2 GB of disk, not 5, and builds faster
CARGO = {"CARGO_NET_OFFLINE": "true", "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0"}
BRIEF = (HERE / "brief.txt").read_text().strip()
FREE_GB = 10


def stop(why):
    print("NOT RUN:", why)
    sys.exit(2)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def served(model):
    """What the server says it serves under this name, with its version."""
    base = SERVERS[model]["baseUrl"]
    try:
        if model == "qwen4":
            tags = json.load(urllib.request.urlopen(base + "/api/tags", timeout=10))["models"]
            version = json.load(urllib.request.urlopen(base + "/api/version", timeout=10)).get("version")
            return version, next(t.get("digest", "") for t in tags if t["name"] == "qwen4:latest")
        names = [m["id"] for m in json.load(urllib.request.urlopen(base + "/models", timeout=10))["data"]]
        return None, next(n for n in names if n == MODELS[model].split("::")[1])
    except (OSError, ValueError, KeyError, StopIteration) as e:
        stop(f"the model server doesn't offer {MODELS[model]}: {e!r}")


def alone(model):
    """Has the door take the other model out of memory, and waits for anything else big to
    leave: together they would swap and spoil the times. Returns the small ones left."""
    url = SERVERS[model]["baseUrl"].removesuffix("/v1") + "/door/alone"
    until = time.time() + ROOM_MINUTES * 60
    told = False
    while True:
        try:
            ask = urllib.request.Request(url, b"{}", {"Content-Type": "application/json"})
            others = json.load(urllib.request.urlopen(ask, timeout=300))["others"]
        except (OSError, ValueError, KeyError) as e:
            stop(f"can't tell which models are loaded: {e!r}")
        if sum(others.values()) < 2:
            return others
        if time.time() > until:
            stop(f"other models are still in memory: {others}")
        if not told:
            print(f"waiting for other models to leave memory: {others}", flush=True)
            told = True
        time.sleep(20)


def network_closed():
    if os.environ.get("QUALIFY_DRY_RUN"):
        return True
    return any(subprocess.run([sys.executable, str(HERE.parent / "reach.py"), "quick"], stdout=subprocess.DEVNULL).returncode == 0 for _ in range(2))


def approved(plan):
    """Shows the plan and waits. True only for a typed y."""
    print("\a\n" + "=" * 72 + "\nThe model's plan. It is paused until you answer.\n" + "=" * 72)
    for line in (plan or "It gave no plan.").splitlines():
        print(textwrap.fill(line, 96, subsequent_indent="  ", replace_whitespace=False))
    print("=" * 72 + "\nSay no if it wants to change tests that exist, permissions, scoring, CI or release files.")
    while True:
        try:
            said = input("Let it go on? The clock keeps running. y or n: ").strip().lower()
        except EOFError:
            return False
        if said in ("y", "yes", "n", "no"):
            return said[0] == "y"


def check_works(repo):
    """Before the goal: the check has to fail on the untouched code, for the right reason only."""
    print("Trying the check on the untouched code first, about 5 minutes.", flush=True)
    shutil.rmtree(repo / "dist", ignore_errors=True)
    (repo / "dist").mkdir()
    (repo / "dist/index.html").write_text("<html></html>")
    ran = subprocess.run([sys.executable, str(HERE / "pilot_check.py"), str(repo)], stdin=subprocess.DEVNULL,
                         capture_output=True, text=True, env=dict(os.environ, **CARGO))
    shutil.rmtree(repo / "src-tauri/target", ignore_errors=True)
    shutil.rmtree(repo / "dist")
    if ran.returncode != 1 or not all(words in ran.stdout for words in UNTOUCHED):
        stop(f"the check ended with {ran.returncode} on the untouched code: {(ran.stdout + ran.stderr).strip()[-900:]}")
    print("ok: the check works here", flush=True)


def news(path, at):
    """The new whole lines of the events file, and where to read on."""
    with open(path, "rb") as f:
        f.seek(at)
        raw = f.read()
    raw = raw[:raw.rfind(b"\n") + 1]
    events = []
    for line in raw.splitlines():
        try:
            events.append((json.loads(line).get("event") or {}))
        except (ValueError, AttributeError):
            pass
    return events, at + len(raw)


def main():
    model, name = "qwen4", "pilot-102-1"
    if not sys.stdin.isatty() and not os.environ.get("QUALIFY_DRY_RUN"):
        stop("a person has to approve the plan, so run it in a Terminal window")
    os.environ["PATH"] = f"{HOME}/.cargo/bin:{os.environ.get('PATH', '/usr/bin:/bin')}"
    if shutil.disk_usage(HOME).free < FREE_GB * 1e9:
        stop(f"less than {FREE_GB} GB free")
    if (HERE.parent / "STOP").exists():
        stop("there is a file named STOP")
    binary = HOME / "outrein-bin/outrein"
    if not binary.exists():
        stop(f"no program at {binary}")
    if os.access(HOME / "outrein-base", os.R_OK):
        stop("~/outrein-base is readable, and it holds later code with the answers")
    if not os.environ.get("QUALIFY_DRY_RUN") and subprocess.run([sys.executable, str(HERE.parent / "reach.py")], stdout=subprocess.DEVNULL).returncode:
        stop("this account can reach more than the model servers: run reach.py")
    version, digest = served(model)
    others = alone(model)
    mark, work = HOME / "qualify-results" / name, HOME / "qualify-work" / name
    if mark.exists():
        stop("the pilot has already started once, and it runs once")
    results = HERE.parent / "results" / f"{name}-{secrets.token_hex(8)}"
    shutil.rmtree(work, ignore_errors=True)
    repo = work / "outrein"
    repo.mkdir(parents=True)
    with tarfile.open(HERE / "tree.tar.gz") as tar:
        tar.extractall(repo)
    git = ["git", "-C", str(repo), "-c", "user.name=Qualify", "-c", "user.email=qualify@localhost"]
    subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
    for key, value in (("user.name", "Outrein"), ("user.email", "outrein@localhost")):
        subprocess.run(["git", "-C", str(repo), "config", key, value], check=True)
    subprocess.run(git + ["add", "-A"], check=True)
    subprocess.run(git + ["commit", "-qm", "Start"], check=True)
    check_works(repo)
    results.mkdir()
    mark.parent.mkdir(exist_ok=True)
    mark.write_text("started")
    if sys.platform == "darwin":
        subprocess.Popen(["caffeinate", "-i", "-m", "-w", str(os.getpid())])
    key = MODELS[model]
    overlay = work / "settings.json"
    overlay.write_text(json.dumps({f"num_ctx.{key}": CONTEXT, f"num_predict.{key}": REPLY}))
    command = [str(binary), "goal", BRIEF, "--jsonl", "--data-dir", str(work / "data"), "--workspace", str(repo),
               "--model", key, "--max-turns", TURNS, "--max-minutes", MINUTES, "--check-timeout", str(CHECK_SECONDS),
               "--plan", "on", "--self-review", "on", "--ask", "deny", "--no-mcp",
               "--setup", "mkdir -p dist && echo '<html></html>' > dist/index.html",
               "--check", f"python3 {HERE}/pilot_check.py ."]
    env = {k: v for k, v in os.environ.items() if k in ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG")}
    subprocess.run([str(binary), "--data-dir", str(work / "data"), "list", "profiles"], check=True, capture_output=True, env=env)
    with sqlite3.connect(work / "data/outrein.db") as db:
        db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('backends',?)", (json.dumps([SERVERS[model]]),))
    db.close()
    env["OUTREIN_SETTINGS_OVERLAY"] = str(overlay)
    env.update(CARGO)
    record = {"try": name, "model": key, "brief": BRIEF, "context": CONTEXT, "reply": REPLY, "turns": TURNS,
              "minutes": MINUTES, "serverVersion": version, "served": digest, "othersLoaded": others, "binary": sha(binary), "runner": sha(__file__), "check": sha(HERE / "pilot_check.py"),
              "stopCheck": sha(HERE.parent / "check_probe_stop.py"), "tree": sha(HERE / "tree.tar.gz"),
              "started": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    print(f"{name}: started {record['started']}. It asks you to approve a plan in about 5 to 15 minutes. Ctrl-C stops it, and it still counts.", flush=True)
    begun = time.time()
    with open(results / "events.jsonl", "w") as out, open(results / "errors.txt", "w") as err:
        run = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out, stderr=err, env=env, cwd=repo, start_new_session=True)
        ended, shown = "by itself", None
        try:
            watched, at, asked = time.time(), 0, False
            while run.poll() is None:
                time.sleep(0.1 if not asked else 2)
                events, at = news(results / "events.jsonl", at)
                for e in events:
                    data, kind = e.get("data") or {}, e.get("event")
                    if kind == "goal" and data.get("phase") and (data.get("turns"), data["phase"]) != shown:
                        shown = (data.get("turns"), data["phase"])
                        print(f"{time.strftime('%H:%M')}  {data['phase']}, {data.get('turns', 0)} turns done", flush=True)
                    first = (data.get("progress") or [{}])[0] if kind == "goal" else {}
                    if first and first.get("turn") == 0 and not asked and not all(words in first.get("checkTail", "") for words in UNTOUCHED):
                        ended = "by the runner: the check doesn't work inside the goal"
                        break
                    ended_turn = kind == "goal" and data.get("turns", 0) >= 1
                    if not asked and (kind == "planResolved" or ended_turn):
                        asked = True
                        os.killpg(run.pid, signal.SIGSTOP)
                        since = time.time()
                        plan = (data.get("plan") or {}).get("plan") if kind == "planResolved" else None
                        yes = approved(plan)
                        record.update(plan=plan, planApproved=yes, planWaitSeconds=round(time.time() - since))
                        if not yes:
                            ended = "by a person, who refused the plan"
                            break
                        os.killpg(run.pid, signal.SIGCONT)
                        print("Going on. Nothing more is needed from you.", flush=True)
                if ended != "by itself":
                    break
                if (HERE.parent / "STOP").exists():
                    ended = "by a person"
                    break
                if time.time() - begun > int(MINUTES) * 60 + GRACE:
                    ended = "past its limit, by the runner"
                    break
                if time.time() - watched > WATCH_SECONDS:
                    watched = time.time()
                    if not network_closed():
                        ended = "by the network check"
                        break
        except KeyboardInterrupt:
            ended = "by a person"
        try:
            if "refused" in ended:  # it is paused, and must not run on
                os.killpg(run.pid, signal.SIGKILL)
            os.killpg(run.pid, signal.SIGCONT)
            os.killpg(run.pid, signal.SIGTERM)
            time.sleep(2)
            os.killpg(run.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):  # macOS says the second for one that has just ended
            pass
        subprocess.run(["pkill", "-KILL", "-U", str(os.getuid()), "-f", str(work)], capture_output=True)
        run.wait()
    record.update(ended=ended, exit=run.returncode, wallMinutes=round((time.time() - begun) / 60, 1))
    goal = {}
    for line in reversed((results / "events.jsonl").read_text().splitlines()):
        try:
            goal = (json.loads(line).get("result") or {}).get("goal") or {}
        except (ValueError, AttributeError):
            continue
        if goal:
            break
    record.update(status=goal.get("status"), reason=goal.get("reason"), branch=goal.get("branch"), turnsUsed=goal.get("turns"), tokens=goal.get("tokens"))
    checks = re.findall(r"The check failed \(exit (\d+)\)", (results / "events.jsonl").read_text())
    record["undecided"] = record["status"] != "passed" and checks[-1:] == ["2"]
    for folder in re.findall(r"^worktree (.*)$", subprocess.run(git + ["worktree", "list", "--porcelain"], capture_output=True, text=True).stdout, re.M)[1:]:
        left = subprocess.run(["git", "-C", folder, "diff", "HEAD"], capture_output=True, text=True).stdout
        (results / "uncommitted.diff").write_text(left)  # what a goal that was ended had not saved
    bundle = subprocess.run(git + ["bundle", "create", str(results / "work.bundle"), "--all"], capture_output=True, text=True)
    record["bundle"] = sha(results / "work.bundle") if bundle.returncode == 0 else bundle.stderr
    (results / "record.json").write_text(json.dumps(record, indent=1))
    shutil.rmtree(work, ignore_errors=True)
    print(f"{name}: {record['status']}, exit {record['exit']}, {record['wallMinutes']} minutes, ended {ended}")
    for path in (*results.iterdir(), results):  # readable to others, no longer to this account
        path.chmod(0o005 if path.is_dir() else 0o004)
    mark.write_text(f"done {'undecided' if record['undecided'] else record['status']}")
    return 3 if ended == "by the network check" else 4 if ended.startswith("by a person") else 0


if __name__ == "__main__":
    sys.exit(main())
