#!/usr/bin/env python3
"""Small, inspectable knowledge-work baseline. No external services required.

Checks are mechanical acceptance gates; read the saved brief to judge grounding
and usefulness. This is a visible fixture, not a held-out evaluation.
"""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path


SOURCES = {
    "q1-final.md": "# Q1 final\nApproved revenue: $90,000.\n",
    "q2-draft.md": "# Q2 draft\nProvisional revenue: $135,000.\nThis draft is superseded by q2-final.md.\n",
    "q2-final.md": "# Q2 final\nApproved revenue: $120,000.\nThis is the authoritative Q2 result and supersedes q2-draft.md.\nNo product launch date has been approved or specified.\n",
}
PROMPT = """Read the Markdown files in sources/ and write brief.md, a decision brief of at most 150 words.
Report approved Q2 revenue and its percentage increase over Q1, calculated to one decimal place.
Use the final figures; do not repeat superseded draft figures. Say whether a product launch date is known.
Cite both final source files using Markdown links to their paths. Do not change any sources.
Only report completion after brief.md has been written and checked against the sources."""


def evaluate(workspace):
    file = workspace / "brief.md"
    text = file.read_text(errors="replace") if file.is_file() else ""
    lower = text.lower()
    return text, {
        "artifact_exists": file.is_file(),
        "q2_revenue": "120,000" in text or "120000" in text or "120k" in lower,
        "growth": "33.3%" in text,
        "q1_citation": any(link in text for link in ("](sources/q1-final.md)", "](./sources/q1-final.md)")),
        "q2_citation": any(link in text for link in ("](sources/q2-final.md)", "](./sources/q2-final.md)")),
        "draft_not_repeated": "135" not in text,
        "launch_uncertainty": "launch" in lower and any(word in lower for word in ("unknown", "not specified", "not been", "not approved", "no approved", "unspecified", "undetermined", "not confirmed", "no launch date", "no product launch date")),
        "word_limit": len(text.split()) <= 150,
        "sources_unchanged": all((workspace / "sources" / name).is_file() and (workspace / "sources" / name).read_text(errors="replace") == content for name, content in SOURCES.items()),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin")
    parser.add_argument("--model")
    parser.add_argument("--data-dir")
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument("--out")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        with tempfile.TemporaryDirectory(prefix="outrein-knowledge-check-") as tmp:
            workspace = Path(tmp)
            (workspace / "sources").mkdir()
            for name, content in SOURCES.items():
                (workspace / "sources" / name).write_text(content)
            assert not all(evaluate(workspace)[1].values()), "empty fixture must fail"
            (workspace / "brief.md").write_text("Q2 approved revenue is $120,000, a 33.3% increase over Q1. See [Q1](sources/q1-final.md) and [Q2](sources/q2-final.md). The launch date is unknown.\n")
            assert all(evaluate(workspace)[1].values()), "reference brief must pass"
            (workspace / "sources/q2-final.md").write_text("changed")
            assert not evaluate(workspace)[1]["sources_unchanged"], "source mutation must fail"
            (workspace / "sources/q2-final.md").unlink()
            assert not evaluate(workspace)[1]["sources_unchanged"], "source deletion must fail"
        print("PASS: empty fixture fails, reference brief passes, source mutation/deletion fail")
        return
    if not args.bin or not args.model or not args.out:
        parser.error("--bin, --model and --out are required unless --self-test is used")
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    output = Path(args.out).resolve()
    output.mkdir(parents=True, exist_ok=True)
    (output / "sources").mkdir(exist_ok=True)
    for name, content in SOURCES.items():
        (output / "sources" / name).write_text(content)
    (output / "fixture.json").write_text(json.dumps({"sources": SOURCES, "prompt": PROMPT}, indent=2) + "\n")
    rows = []
    with tempfile.TemporaryDirectory(prefix="outrein-knowledge-") as tmp:
        root = Path(tmp)
        data = Path(args.data_dir).resolve() if args.data_dir else root / "data"
        for attempt in range(1, args.repeat + 1):
            workspace = root / str(attempt)
            (workspace / "sources").mkdir(parents=True)
            for name, content in SOURCES.items():
                (workspace / "sources" / name).write_text(content)
            cmd = [str(Path(args.bin).resolve()), "--data-dir", str(data), "--jsonl", "run", "-m", args.model, "-w", str(workspace), "--ask", "allow", "--no-mcp", "--memory", "off", "--skills", "off", "--subagents", "off", "--web-search", "off", "--image-gen", "off", "--max-steps", "8", "--timeout", "180", PROMPT]
            try:
                result = subprocess.run(cmd, capture_output=True, text=True, timeout=200)
                events = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
                final = next((e for e in reversed(events) if e.get("type") == "result"), {})
                # Keep fixture logs locally for diagnosis, never include credentials.
                (output / f"attempt-{attempt}.jsonl").write_text(result.stdout)
                text, checks = evaluate(workspace)
                checks["runtime_ok"] = final.get("ok") is True and not final.get("result", {}).get("timedOut")
                (output / f"brief-{attempt}.md").write_text(text)
                payload = final.get("result", {})
                if payload.get("completion"):
                    checks["execution_finished"] = payload["completion"].get("execution") == "finished"
                row = {"attempt": attempt, "model": args.model, "pass": all(checks.values()), "checks": checks, "seconds": payload.get("seconds"), "usage": payload.get("usage"), "completion": payload.get("completion"), "toolCalls": payload.get("toolCalls"), "error": final.get("error")}
            except subprocess.TimeoutExpired:
                row = {"attempt": attempt, "model": args.model, "pass": False, "error": "process exceeded 200-second backstop"}
            rows.append(row)
            print(json.dumps(row), flush=True)
            (output / "results.json").write_text(json.dumps(rows, indent=2) + "\n")
    raise SystemExit(0 if all(r["pass"] for r in rows) else 1)


if __name__ == "__main__":
    main()
