#!/usr/bin/env python3
"""Runs the three practice tries, one after another, in the worker's account.

    qualify_all.py

Start it once and leave it. If it stops, or the Mac restarts, run the same line
again: it carries on after the tries that are done. It needs nobody present. It
stops by itself when the network is no longer closed, and these files beside the
qualify folder stop it from outside: STOP ends the try that is running, PAUSE
lets that try finish first. It judges nothing.
"""
import os, shutil, subprocess, sys, tarfile, time, urllib.request
from pathlib import Path

from qualify_run import CARGO

HERE = Path(__file__).resolve().parent
SHARED = HERE.parent
MARKS = Path.home() / "qualify-results"
LOG = SHARED / "results/queue.log"
ORDER = [(task, "qwen4", "1") for task in ("t4", "t5", "t6")]
NEEDED = 2  # passes
DOORS = {"qwen4": "http://127.0.0.1:11500/api/version", "qwen3-coder": "http://127.0.0.1:11501/v1/models"}
PATIENCE = float(os.environ.get("QUALIFY_PATIENCE_MINUTES", 10)) * 60
FREE_GB = 10


def say(text):
    line = f"{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())} {text}"
    print(line, flush=True)
    with open(LOG, "a") as f:
        f.write(line + "\n")


def end(text, code):
    say(text)
    sys.exit(code)


def answers(model):
    try:
        with urllib.request.urlopen(DOORS[model], timeout=20) as r:
            return r.status == 200
    except OSError:
        return False


def wait_for(model):
    until, told = time.time() + PATIENCE, False
    while not answers(model):
        if not told:
            say(f"waiting: {model}'s server or the door doesn't answer")
            told = True
        if time.time() > until:
            end(f"HALTED: {model} didn't come back. Start its server and the door, then run this again", 2)
        time.sleep(5)


def asked_to_stop():
    for name in ("STOP", "PAUSE"):
        if (SHARED / name).exists():
            end(f"HALTED: a person asked, with {name}. Remove that file, then run this again", 4)


def mark(name):
    path = MARKS / name
    return path.read_text().strip() if path.exists() else None


def tidy(since):
    """Removes what a try left in the shared temporary folder, so the next can't read it."""
    for path in Path("/tmp").resolve().iterdir():
        try:
            info = path.lstat()
            if info.st_uid != os.getuid() or info.st_ctime < since or path.name.startswith("com.apple"):
                continue
            shutil.rmtree(path) if path.is_dir() and not path.is_symlink() else path.unlink()
        except OSError:
            pass


def check_works(task):
    """Before a task's try: its check must build here and fail on the untouched code."""
    done = MARKS / f"check-works-{task}"
    if done.exists():
        return
    work = Path.home() / "qualify-work/checks"
    for task in (task,):
        asked_to_stop()
        shutil.rmtree(work, ignore_errors=True)
        work.mkdir(parents=True)
        with tarfile.open(HERE / "trees" / f"{task}.tar.gz") as tar:
            tar.extractall(work)
        say(f"{task}: trying its check on the untouched code")
        began = time.time()
        ran = subprocess.run([sys.executable, str(HERE / "qualify_check.py"), task, str(work)], stdin=subprocess.DEVNULL,
                             capture_output=True, text=True, env=dict(os.environ, **CARGO))
        if ran.returncode != 1:
            end(f"HALTED: {task}'s check ended with {ran.returncode} on the untouched code: {(ran.stdout + ran.stderr).strip()[-600:]}", 2)
        say(f"{task}: its check works, {round((time.time() - began) / 60, 1)} minutes")
    shutil.rmtree(work, ignore_errors=True)
    MARKS.mkdir(exist_ok=True)
    done.write_text("yes")


def one(task, model, number):
    """Runs one try, and returns the runner's exit code. It waits out a start that is refused."""
    until, name = time.time() + PATIENCE, f"{task}-{model}-{number}"
    while True:
        asked_to_stop()
        wait_for(model)
        if shutil.disk_usage(Path.home()).free < FREE_GB * 1e9:
            end(f"HALTED: less than {FREE_GB} GB free. Make room, then run this again", 2)
        began = time.time()
        ran = subprocess.run([sys.executable, str(HERE / "qualify_run.py"), task, model, number], stdout=subprocess.PIPE, text=True)
        tidy(began)
        last = (ran.stdout.strip().splitlines() or ["it said nothing"])[-1]
        say(last if ran.returncode != 1 else f"{name}: the runner failed")
        if mark(name) is not None or ran.returncode != 2:
            return ran.returncode
        if time.time() > until:
            end(f"HALTED: {name} can't start: {last}", 2)
        time.sleep(30 if PATIENCE > 60 else 1)


def main():
    if not os.access(SHARED / "results", os.W_OK):
        sys.exit("There is no results folder yet. Run start.sh in your own account first.")
    os.environ["PATH"] = f"{Path.home()}/.cargo/bin:{os.environ.get('PATH', '/usr/bin:/bin')}"
    awake = subprocess.Popen(["caffeinate", "-i", "-m", "-w", str(os.getpid())]) if sys.platform == "darwin" else None
    say(f"queue: {sum((mark('-'.join(t)) or '').startswith('done') for t in ORDER)} of {len(ORDER)} done")
    undecided = 0
    try:
        for place, (task, model, n) in enumerate(ORDER, 1):
            check_works(task)
            broken = False
            for number in (n, n + "r"):  # a try that infrastructure broke is repeated once
                name, state = f"{task}-{model}-{number}", mark(f"{task}-{model}-{number}")
                if state == "started":
                    say(f"{name}: broken off before its end, by a crash or a restart")
                    broken = True
                    continue
                if state is None and (number == n or broken):
                    say(f"{name}: starting, {place} of {len(ORDER)}")
                    code = one(task, model, number)
                    if code == 3:
                        end("HALTED FOR SAFETY: the network was no longer closed during a try", 3)
                    undecided = undecided + 1 if mark(name) == "done undecided" else 0
                    if undecided == 2:
                        end("HALTED: the check couldn't decide in two tries in a row. For the reviewer to look at", 2)
                    if code == 4:
                        end("HALTED: a person stopped the try", 4)
                    state = mark(name)
                    if state != "done passed" and not answers(model):  # it may have died under the try
                        say(f"{name}: the model server or the door doesn't answer after it. For the reviewer to judge")
                        (MARKS / f"{name}-server-gone").write_text("yes")
                broken = state == "started" or (MARKS / f"{name}-server-gone").exists()
                if not broken:
                    break
            lost = sum(1 for t, m, k in ORDER[:place] if "done passed" not in (mark(f"{t}-{m}-{k}"), mark(f"{t}-{m}-{k}r")))
            if lost > len(ORDER) - NEEDED:
                end(f"ALL DONE: stopped early, {lost} tries didn't pass, so {NEEDED} of {len(ORDER)} can't be reached", 0)
        end(f"ALL DONE: {len(ORDER)} of {len(ORDER)} tries have run", 0)
    except KeyboardInterrupt:
        end("HALTED: Control-C. Run this again to carry on", 4)
    finally:
        if awake:
            awake.terminate()


if __name__ == "__main__":
    main()
