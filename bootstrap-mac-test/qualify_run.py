#!/usr/bin/env python3
"""Runs one qualification try in the worker's account and keeps its record.

    qualify_run.py TASK MODEL TRY        such as: qualify_run.py t4 qwen4 1

Unpacks the task as a new repository with one commit, runs one goal on it with
the settings fixed in the plan, and saves the events, the result and the branch
in the shared results folder, where this account can add but not list. It never
judges a try: a reviewer does that elsewhere. A file named STOP beside the
qualify folder ends the try. So does a network that is no longer closed.
Exit 0 the try ran, 2 it could not start, 3 the network check failed, 4 stopped by a person.
"""
import hashlib, json, os, re, secrets, shutil, signal, sqlite3, subprocess, sys, tarfile, time, urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOME = Path.home()
MODELS = {"qwen4": "ollama::qwen4:latest", "qwen3-coder": "omlx::Qwen3-Coder-30B-A3B-Instruct-4bit"}
# Only the one the try needs, through model_door.py
SERVERS = {"qwen4": {"id": "ollama", "name": "Ollama", "kind": "ollama", "baseUrl": "http://127.0.0.1:11500", "enabled": True},
           "qwen3-coder": {"id": "omlx", "name": "oMLX", "kind": "omlx", "baseUrl": "http://127.0.0.1:11501/v1", "enabled": True}}
CONTEXT, REPLY, TURNS, MINUTES = "32768", "8192", "12", "30"
CHECK_SECONDS = 1200
ROOM_MINUTES = 5  # how long to wait for other models to leave memory
WATCH_SECONDS = 600  # how often the network is checked during a try
GRACE = 5 * 60  # a check under way when the time is up may finish, then the try is ended
# No debug information: a try then needs about 2 GB of disk, not 5, and builds faster
CARGO = {"CARGO_NET_OFFLINE": "true", "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0"}
BRIEFS = json.loads((HERE / "briefs.json").read_text())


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


def main(task, model, number):
    if task not in BRIEFS or model not in MODELS or not re.fullmatch(r"[1-3]r?", number):
        stop("use t4, t5 or t6, then qwen4 or qwen3-coder, then 1, 2 or 3 (1r repeats a try that infrastructure broke)")
    binary = HOME / "outrein-bin/outrein"
    if not binary.exists():
        stop(f"no program at {binary}")
    if os.access(HOME / "outrein-base", os.R_OK):
        stop("~/outrein-base is readable, and it holds later code with the answers")
    if not os.environ.get("QUALIFY_DRY_RUN") and subprocess.run([sys.executable, str(HERE.parent / "reach.py")], stdout=subprocess.DEVNULL).returncode:
        stop("this account can reach more than the model servers: run reach.py")
    version, digest = served(model)
    others = alone(model)
    name = f"{task}-{model}-{number}"
    mark, work = HOME / "qualify-results" / name, HOME / "qualify-work" / name
    if mark.exists():
        stop(f"{name} has already started once, and a try runs once")
    results = HERE.parent / "results" / f"{name}-{secrets.token_hex(8)}"
    shutil.rmtree(work, ignore_errors=True)
    results.mkdir()
    mark.parent.mkdir(exist_ok=True)
    mark.write_text("started")
    repo = work / "outrein"
    repo.mkdir(parents=True)
    with tarfile.open(HERE / "trees" / f"{task}.tar.gz") as tar:
        tar.extractall(repo)
    git = ["git", "-C", str(repo), "-c", "user.name=Qualify", "-c", "user.email=qualify@localhost"]
    subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
    for key, value in (("user.name", "Outrein"), ("user.email", "outrein@localhost")):
        subprocess.run(["git", "-C", str(repo), "config", key, value], check=True)
    subprocess.run(git + ["add", "-A"], check=True)
    subprocess.run(git + ["commit", "-qm", "Start"], check=True)
    key = MODELS[model]
    overlay = work / "settings.json"
    overlay.write_text(json.dumps({f"num_ctx.{key}": CONTEXT, f"num_predict.{key}": REPLY}))
    command = [str(binary), "goal", BRIEFS[task], "--jsonl", "--data-dir", str(work / "data"), "--workspace", str(repo),
               "--model", key, "--max-turns", TURNS, "--max-minutes", MINUTES, "--check-timeout", str(CHECK_SECONDS),
               "--plan", "on", "--self-review", "on", "--ask", "deny", "--no-mcp",
               "--setup", "mkdir -p dist && echo '<html></html>' > dist/index.html",
               "--check", f"python3 {HERE}/qualify_check.py {task} ."]
    env = {k: v for k, v in os.environ.items() if k in ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG")}
    subprocess.run([str(binary), "--data-dir", str(work / "data"), "list", "profiles"], check=True, capture_output=True, env=env)
    with sqlite3.connect(work / "data/outrein.db") as db:
        db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('backends',?)", (json.dumps([SERVERS[model]]),))
    db.close()
    env["OUTREIN_SETTINGS_OVERLAY"] = str(overlay)
    env.update(CARGO)
    record = {"try": name, "model": key, "brief": BRIEFS[task], "context": CONTEXT, "reply": REPLY, "turns": TURNS,
              "minutes": MINUTES, "serverVersion": version, "served": digest, "othersLoaded": others, "binary": sha(binary), "runner": sha(__file__), "check": sha(HERE / "qualify_check.py"),
              "visible": sha(HERE / "visible" / f"{task}.rs"), "tree": sha(HERE / "trees" / f"{task}.tar.gz"),
              "started": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    print(f"{name}: started {record['started']}. Leave the Mac to it. Ctrl-C stops the try, and it still counts.", flush=True)
    begun = time.time()
    with open(results / "events.jsonl", "w") as out, open(results / "errors.txt", "w") as err:
        run = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out, stderr=err, env=env, cwd=repo, start_new_session=True)
        ended = "by itself"
        try:
            watched = time.time()
            while run.poll() is None:
                time.sleep(2)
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
    bundle = subprocess.run(git + ["bundle", "create", str(results / "work.bundle"), "--all"], capture_output=True, text=True)
    record["bundle"] = sha(results / "work.bundle") if bundle.returncode == 0 else bundle.stderr
    (results / "record.json").write_text(json.dumps(record, indent=1))
    shutil.rmtree(work, ignore_errors=True)
    print(f"{name}: {record['status']}, exit {record['exit']}, {record['wallMinutes']} minutes, ended {ended}")
    for path in (*results.iterdir(), results):  # readable to others, no longer to this account
        path.chmod(0o005 if path.is_dir() else 0o004)
    mark.write_text(f"done {'undecided' if record['undecided'] else record['status']}")
    return {"by the network check": 3, "by a person": 4}.get(ended, 0)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(*sys.argv[1:]))
