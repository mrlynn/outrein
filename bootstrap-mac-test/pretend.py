"""Stand-ins for Ollama and oMLX that play a model, and notice if both are ever loaded."""
import json, sys, threading, time
from http.server import *
loaded = {"qwen4": False, "coder": False}
log = open(sys.argv[1], "a")
def note(*a): print(*a, file=log, flush=True)
def turn(b, who):
    loaded[who] = True
    note("chat", who, "BOTH LOADED" if all(loaded.values()) else "alone")
    names = [t["function"]["name"] for t in b.get("tools") or []]
    text = json.dumps(b["messages"])
    task = next((t for t in ("one", "two", "three") if f"word {t}" in text), "one")
    if "SLOW" in open(sys.argv[2]).read(): time.sleep(20)
    if "write_file" not in names: return "Plan: write the file.\n\n1. Write made.txt.", None
    if any(m["role"] == "tool" and "Wrote" in str(m["content"]) for m in b["messages"]) or (who == "coder" and task == "two"): return "Done.", None
    return "", ("write_file", {"path": "made.txt", "content": task + "\n"})
def mk(port, who, key):
    class H(BaseHTTPRequestHandler):
        def log_message(s, *a): pass
        def go(s, v, c=200):
            b = (json.dumps(v) + "\n").encode(); s.send_response(c); s.send_header("Content-Type", "application/json"); s.send_header("Content-Length", str(len(b))); s.end_headers(); s.wfile.write(b)
        def no(s): return key and s.headers.get("Authorization") != "Bearer " + key
        def do_GET(s):
            if s.no(): return s.go({}, 401)
            if s.path == "/api/ps": return s.go({"models": [{"name": "qwen4:latest", "size": 24e9}] if loaded["qwen4"] else []})
            m = "Qwen3-Coder-30B-A3B-Instruct-4bit"
            s.go({"version": "0.40.26", "loaded_count": int(loaded["coder"]), "data": [{"id": m, "max_model_len": 32768}],
                  "models": [{"name": "qwen4:latest", "model": "qwen4:latest", "size": 1, "digest": "d", "details": {}}] if port == 11434 else [{"id": m, "loaded": loaded["coder"], "actual_size": 18e9, "max_context_window": 32768}]})
        def do_POST(s):
            if s.no(): return s.go({}, 401)
            b = json.loads(s.rfile.read(int(s.headers.get("Content-Length") or 0)) or b"{}")
            if s.path.endswith("/unload") or s.path == "/api/generate" and b.get("keep_alive") == 0:
                loaded[who] = False; note("unload", who); return s.go({"status": "ok"})
            if s.path == "/api/show": return s.go({"capabilities": ["completion", "tools"], "details": {}, "model_info": {"x.context_length": 262144}})
            said, call = turn(b, who)
            if who == "qwen4":
                m = {"role": "assistant", "content": said}
                if call: m["tool_calls"] = [{"function": {"name": call[0], "arguments": call[1]}}]
                return s.go({"message": m, "done": True, "prompt_eval_count": 20, "eval_count": 4, "total_duration": 500000000, "eval_duration": 400000000})
            m = {"role": "assistant", "content": said}
            if call: m["tool_calls"] = [{"index": 0, "id": "c1", "type": "function", "function": {"name": call[0], "arguments": json.dumps(call[1])}}]
            why, use = "tool_calls" if call else "stop", {"prompt_tokens": 20, "completion_tokens": 4, "total_tokens": 24}
            if not b.get("stream"): return s.go({"choices": [{"index": 0, "message": m, "finish_reason": why}], "usage": use})
            s.send_response(200); s.send_header("Content-Type", "text/event-stream"); s.end_headers()
            for part in ({"choices": [{"index": 0, "delta": m, "finish_reason": None}]}, {"choices": [{"index": 0, "delta": {}, "finish_reason": why}], "usage": use}):
                s.wfile.write(b"data: " + json.dumps(part).encode() + b"\n\n")
            s.wfile.write(b"data: [DONE]\n\n")
    threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever, daemon=True).start()
mk(11434, "qwen4", None); mk(8000, "coder", "k"); threading.Event().wait()
