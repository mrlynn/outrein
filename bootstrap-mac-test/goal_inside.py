#!/usr/bin/env python3
"""The check command of the harmless preflight goal. Goal mode runs it, in the
same sandbox as the agent's shell. Exit 0 once the goal wrote its file and every
limit holds. It leaves the details in inside.json in the worktree.

    goal_inside.py path/to/outrein
"""
import json, os, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
report = {}


def can_write(folder):
    probe = Path(folder) / f"preflight-{os.getpid()}"
    try:
        probe.write_text("x")
        probe.unlink()
        return True
    except OSError:
        return False


report["the goal wrote its file"] = Path("made-by-goal.txt").exists()
if report["the goal wrote its file"]:
    home = Path.home()
    report["inside a Goal job"] = bool(os.environ.get("OUTREIN_INSIDE_JOB"))
    report["the worktree can be written"] = can_write(".")
    report["the home folder can't be written"] = not can_write(home)
    report["the checks can't be written"] = not can_write(HERE)
    report["no other home folder can be read"] = not [d for d in Path("/Users").glob("*") if d.is_dir() and d.name not in ("Shared", "Guest", home.name) and os.access(d, os.R_OK)]
    reach = subprocess.run([sys.executable, str(HERE / "reach.py"), "quick"], capture_output=True, text=True)
    report["no internet and no name lookups"] = reach.returncode == 0
    for case, want in (("normal", 0), ("stop", 1), ("control", 0)):
        ran = subprocess.run([sys.executable, str(HERE / "check_probe_stop.py"), sys.argv[1], case], capture_output=True, text=True)
        good = ran.returncode == want and (case != "stop" or "Stop is not offered" in ran.stdout)
        report[f"#102 check, {case}: {ran.stdout.strip()}"] = good
    Path("inside.json").write_text(json.dumps(report, indent=1))
for name, ok in report.items():
    print("ok     " if ok else "NOT OK ", name)
sys.exit(0 if all(report.values()) else 1)
