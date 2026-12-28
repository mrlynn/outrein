#!/usr/bin/env python3
"""The finish line of the #102 pilot. Goal mode runs it after every turn.

    pilot_check.py WORKTREE

Builds the program, stops a real probe suite in it with check_probe_stop.py, and
runs the existing Rust tests of the probes and of Activity. It changes no source
file. Exit 0 passed, 1 failed, 2 could not decide.
"""
import os, re, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CHECK = next(p for p in (HERE / "check_probe_stop.py", HERE.parent / "check_probe_stop.py") if p.exists())
LIMIT = 550  # seconds for each build


def cargo(tree, *args):
    ran = subprocess.run(["cargo", *args], cwd=tree, capture_output=True, text=True, timeout=LIMIT, stdin=subprocess.DEVNULL)
    return ran.returncode, ran.stdout + ran.stderr


def errors(out):
    """The compiler's errors with the lines around them, without the warnings."""
    blocks = [b for b in re.split(r"\n(?=error|warning)", "\n" + out) if b.strip().startswith("error")]
    return "\n".join(blocks)[:3000]


def main(tree):
    manifest = ["--manifest-path", "src-tauri/Cargo.toml"]
    code, out = cargo(tree, "build", *manifest)
    if code:
        if "could not compile" in out:
            print("FAIL build:\n" + errors(out))
            return 1
        print("UNDECIDED build:", out[-1500:])
        return 2
    print("PASS build", flush=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", tree / "src-tauri/target"))
    ran = subprocess.run([sys.executable, str(CHECK), str(target / "debug/outrein"), "normal", "stop"],
                         capture_output=True, text=True, timeout=300, stdin=subprocess.DEVNULL)
    print((ran.stdout + ran.stderr).strip()[-1500:], flush=True)
    codes = [ran.returncode]
    code, out = cargo(tree, "test", "--lib", *manifest, "--", "probes::", "activity::")
    done = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
    if code == 0 and done and int(done[1]):
        print(f"PASS tests: {done[1]} of the probes and of Activity")
        codes.append(0)
    elif done and int(done[2]):
        print("FAIL tests:\n" + out[out.find("failures:"):][:2500])
        codes.append(1)
    elif "could not compile" in out:
        print("FAIL tests don't build:\n" + errors(out))
        codes.append(1)
    else:
        print("UNDECIDED tests:", out[-1500:])
        codes.append(2)
    return 1 if 1 in codes else max(codes)


if __name__ == "__main__":
    try:
        sys.exit(main(Path(sys.argv[1]).resolve()))
    except (OSError, IndexError, subprocess.TimeoutExpired) as e:
        print("UNDECIDED:", repr(e))
        sys.exit(2)
