#!/usr/bin/env python3
"""Black-box backend contracts through the actual Outrein headless binary.

No model, credentials, or third-party Python packages required. Each case uses
an isolated database and workspace plus a loopback fake inference server.
Failures are findings, not expected-pass snapshots of broken behavior.
"""

import argparse
import json
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def sse(value):
    return "data: " + json.dumps(value) + "\r\n\r\n"


def completion(text="CONTRACT_OK", usage=True):
    body = ": keep-alive\r\n\r\n" + sse({"choices": [{"delta": {"content": text}}]})
    body += sse({"choices": [{"delta": {}, "finish_reason": "stop"}]})
    if usage:
        body += sse({"choices": [], "usage": {"prompt_tokens": 17, "completion_tokens": 3}})
    return body + "data: [DONE]\r\n\r\n"


CASES = [
    "openai-text-usage", "openai-missing-usage", "openai-logprobs-fallback",
    "openai-tool-fragments", "openai-stream-error", "openai-malformed-event",
    "openai-truncated-text", "openai-truncated-tool", "openai-cancel-before-headers",
    "openai-cancel-stream", "openai-cancel-error-body", "openai-model-modalities",
    "ollama-text-usage", "ollama-stream-error", "ollama-truncated-text",
    "ollama-cancel-before-headers", "ollama-cancel-stream", "ollama-cancel-error-body",
    "openai-project-skill-wiki-mcp",
    "openai-separate-reasoning", "ollama-separate-reasoning",
    "omlx-model-modalities",
    "openai-task-check-answer", "openai-task-check-exhausted", "openai-task-check-blocked",
    "openai-task-check-cancel", "openai-check-env-literal", "openai-grounded-tool-search",
    "openai-unavailable-search-tool", "openai-promise-tool", "openai-check-step-budget-tool",
    "openai-check-review-tool", "openai-check-spoof-tool",
    "openai-length-text", "openai-length-tool", "ollama-length-text",
    "openai-require-verified", "openai-tool-check-pass",
    "openai-tool-check-fail", "openai-tool-check-blocked", "openai-output-budget",
    "omlx-wire-tool-names", "omlx-hidden-length-tool", "omlx-hidden-length-text",
    "openai-recovery-tool-pass", "openai-recovery-tool-check-fail",
    "openai-recovery-tool-step-budget", "openai-recovery-cancel-tool",
    "openai-syntax-tool-recovery", "openai-syntax-tool-exhausted",
    "omlx-protocol-tool-markup-pass", "omlx-protocol-tool-empty-pass",
    "omlx-protocol-tool-exhausted", "omlx-protocol-tool-step-budget",
    "omlx-protocol-tool-shared-budget", "omlx-protocol-tool-cancel",
    "omlx-protocol-tool-hard-budget",
    'openai-handoff-tool-pass',
    'openai-handoff-tool-fail',
    'openai-handoff-tool-repair',
    'openai-handoff-tool-exhausted',
    'openai-handoff-tool-budget',
    'openai-handoff-tool-no-check',
    'openai-handoff-tool-ignored',
    'openai-handoff-tool-markup',
    'openai-handoff-tool-empty',
    'openai-handoff-tool-cancel',
    'openai-handoff-tool-review',
    'openai-handoff-tool-truncated',
    'openai-ceiling-tool',
    'ollama-ceiling-tool',
    'openai-ceiling-low-tool',
]

MCP_FIXTURE = '''
import json, sys
for line in sys.stdin:
    r = json.loads(line)
    if 'id' not in r: continue
    m = r.get('method')
    if m == 'initialize':
        v = {'protocolVersion':r['params']['protocolVersion'],'capabilities':{'tools':{}},'serverInfo':{'name':'fixture','version':'1'}}
    elif m == 'tools/list':
        v = {'tools':[{'name':'echo','description':'Echo fixture text','inputSchema':{'type':'object','properties':{'text':{'type':'string'}},'required':['text']}}]}
    elif m == 'tools/call':
        v = {'content':[{'type':'text','text':'MCP_EVIDENCE: '+r['params']['arguments']['text']}],'isError':False}
    else:
        print(json.dumps({'jsonrpc':'2.0','id':r['id'],'error':{'code':-32601,'message':'Method not found'}}),flush=True)
        continue
    print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':v}),flush=True)
'''


def run_case(binary, case):
    requests = []
    is_ollama = case.startswith("ollama-")
    integration = case.endswith("project-skill-wiki-mcp")
    stop = threading.Event()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def send_body(self, body, status=200, content_type="text/event-stream"):
            raw = body.encode()
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            # Deliberately split transport chunks inside JSON.
            for offset in range(0, len(raw), 7):
                self.wfile.write(raw[offset:offset + 7])
            self.wfile.flush()

        def do_GET(self):
            if self.path == "/v1/models":
                names = ["contract", "nomic-embed-text", "whisper-large-v3", "Qwen3-TTS"]
                self.send_body(json.dumps({"data": [{"id": n} for n in names]}), content_type="application/json")
            elif self.path == "/v1/models/status" and case.startswith("omlx-"):
                self.send_body(json.dumps({"models": [
                    {"id": "contract", "model_type": "llm", "max_context_window": 40960},
                    {"id": "nomic-embed-text", "model_type": "embedding"},
                    {"id": "whisper-large-v3", "model_type": "audio_stt"},
                    {"id": "Qwen3-TTS", "model_type": "audio_tts"},
                ]}), content_type="application/json")
            else:
                self.send_body("{}", content_type="application/json")

        def do_POST(self):
            raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            body = json.loads(raw or b"{}")
            if self.path not in ("/v1/chat/completions", "/api/chat"):
                self.send_body("{}", content_type="application/json")
                return
            requests.append({"body": body, "authenticated": self.headers.get("Authorization") == "Bearer contract-fixture-key"})
            try:
                if case.endswith("cancel-before-headers"):
                    stop.wait(10)
                    return
                if case.endswith("cancel-error-body"):
                    self.send_response(400)
                    self.send_header("Content-Length", "1000")
                    self.end_headers()
                    self.wfile.write(b"error")
                    self.wfile.flush()
                    stop.wait(10)
                    return
                if case.endswith("cancel-stream"):
                    self.send_response(200)
                    self.send_header("Content-Type", "application/x-ndjson" if is_ollama else "text/event-stream")
                    self.end_headers()
                    self.wfile.write((json.dumps({"message": {"role": "assistant", "content": "PARTIAL"}, "done": False}) + "\n" if is_ollama else sse({"choices": [{"delta": {"content": "PARTIAL"}}]})).encode())
                    self.wfile.flush()
                    stop.wait(10)
                    return
                if "-ceiling-" in case or case.startswith("openai-handoff-"):
                    n = len(requests)
                    def emit_call(name, arguments, reason="tool_calls", count=3):
                        if is_ollama:
                            value = {"message": {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": name, "arguments": arguments}}]}, "done": True, "done_reason": reason, "eval_count": count, "prompt_eval_count": 17}
                            self.send_body(json.dumps(value)+"\n", content_type="application/x-ndjson")
                        else:
                            self.send_body(sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "handoff_"+str(n), "function": {"name": name, "arguments": json.dumps(arguments)}}]}, "finish_reason": reason}]})+sse({"choices": [], "usage": {"prompt_tokens": 17, "completion_tokens": count}})+"data: [DONE]\n\n")
                    def emit_answer(text="CONTRACT_OK"):
                        if is_ollama:
                            self.send_body(json.dumps({"message": {"role":"assistant","content":text},"done":True,"done_reason":"stop","eval_count":3,"prompt_eval_count":17})+"\n",content_type="application/x-ndjson")
                        else: self.send_body(completion(text))
                    if "-ceiling-" in case:
                        if n == 1:
                            emit_call("write_file", {"path":"forbidden.txt","content":"no"}, "length", (body.get("options") or {}).get("num_predict", body.get("max_tokens", 0)))
                        elif n == 2: emit_call("write_file", {"path":"proof.txt","content":"CONTRACT_OK"})
                        else: emit_answer()
                    elif case.endswith("budget"):
                        if body.get("tools"): emit_call("list_dir", {"path":"."})
                        else: emit_answer()
                    elif n == 1:
                        emit_call("write_file", {"path":"proof.txt","content":"WRONG" if case.endswith(("fail","repair","exhausted")) else "CONTRACT_OK"})
                    elif case.endswith("no-check"):
                        if body.get("tools"): emit_call("run_shell", {"command":"printf subset-pass"})
                        else: emit_answer()
                    elif n in (2,3):
                        if case.endswith("review"): emit_call("read_file", {"path":"proof.txt"})
                        else: emit_call("run_shell", {"command":"printf subset-pass"})
                    elif n == 4 and case.endswith("cancel"):
                        stop.wait(10)
                        return
                    elif n == 4 and case.endswith("ignored"):
                        emit_call("write_file", {"path":"forbidden.txt","content":"no"})
                    elif n == 4 and case.endswith("markup"):
                        emit_answer("<tool_call>\n<function=write_file>\n<parameter=path>forbidden.txt</parameter>\n</function>")
                    elif n == 4 and case.endswith("empty"): emit_answer("")
                    elif case.endswith("truncated"):
                        emit_call("write_file", {"path":"forbidden.txt","content":"no"}, "length", body["max_tokens"])
                    elif n == 5 and case.endswith("repair"):
                        emit_call("write_file", {"path":"proof.txt","content":"CONTRACT_OK"})
                    else: emit_answer()
                    return
                if case.startswith("omlx-protocol-"):
                    n = len(requests)
                    if case.endswith("cancel") and n == 2:
                        stop.wait(10)
                        return
                    def native(calls, reason="tool_calls", usage=None):
                        value = {"choices": [{"delta": {"tool_calls": [{"index": i, "id": "call_"+str(i), "function": {"name": name, "arguments": json.dumps(args)}} for i, (name,args) in enumerate(calls)]}, "finish_reason": reason}]}
                        if usage is not None: value["usage"] = {"completion_tokens": usage}
                        self.send_body(sse(value)+"data: [DONE]\n\n")
                    if case.endswith("hard-budget") and n < 5:
                        native([("read_file", {"path": "config.js", "offset": n, "limit": 1})])
                    elif case.endswith("step-budget") and n < 5:
                        native([("list_dir", {"path": "."})])
                    elif case.endswith("shared-budget") and n == 1:
                        native([("write_file", {"path":"forbidden.txt","content":"no"})], usage=body['max_tokens'])
                    elif n == 1 or not case.endswith("pass"):
                        if case.endswith("markup-pass"):
                            self.send_body(completion("POISON_PROTOCOL\n<function=write_file>\n<parameter=path>\nforbidden.txt\n</parameter>\n</function>\n</tool_call>"))
                        else:
                            native([("write_file", {"path":"forbidden.txt","content":"no"}), ("read_file", {})])
                    elif n == 2:
                        native([("write_file", {"path":"proof.txt","content":"CONTRACT_OK"})])
                    else:
                        self.send_body(completion())
                    return
                if case.startswith("openai-recovery-"):
                    n = len(requests)
                    if case == "openai-recovery-cancel-tool" and n > 1:
                        stop.wait(10)
                        return
                    limited = n == 1 or (case.endswith("check-fail") and n == 3)
                    if case.endswith("step-budget"):
                        # Exercise the existing shared recovery allowance across a handoff.
                        limited = n in (3, 5)
                    if limited:
                        call = {"index": 0, "id": "discarded", "function": {"name": "write_file", "arguments": json.dumps({"path": "forbidden.txt", "content": "MUST_NOT_EXECUTE"})}}
                        self.send_body(sse({"choices": [{"delta": {"content": "POISON_PARTIAL_REPLY", "tool_calls": [call]}, "finish_reason": "tool_calls"}]}) + sse({"usage": {"completion_tokens": body['max_tokens']}}) + "data: [DONE]\n\n")
                    elif case.endswith("step-budget") or (case.endswith("pass") and n == 2):
                        args = {"path": "proof.txt" if case.endswith("pass") else "progress.txt", "content": "CONTRACT_OK" if case.endswith("pass") else str(n)}
                        self.send_body(sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "fresh_"+str(n), "function": {"name": "write_file", "arguments": json.dumps(args)}}]}, "finish_reason": "tool_calls"}]}) + "data: [DONE]\n\n")
                    else:
                        self.send_body(completion())
                    return
                if case.startswith("openai-syntax-"):
                    n = len(requests)
                    if (case.endswith("exhausted") and n == 5) or (case.endswith("recovery") and n == 4):
                        self.send_body(completion())
                        return
                    command = "printf x >> attempts.txt; python3 -c \"print('broken)\""
                    if case.endswith("recovery") and n == 3:
                        command = "python3 <<'PY'\nfrom pathlib import Path\nPath('proof.txt').write_text('CONTRACT_OK')\nPY"
                    self.send_body(sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "syntax_"+str(n), "function": {"name": "run_shell", "arguments": json.dumps({"command": command})}}]}, "finish_reason": "tool_calls"}]}) + "data: [DONE]\n\n")
                    return
                if case == "omlx-wire-tool-names":
                    sequence = [("search_text", {"pattern": "port"}),
                                ("find_paths", {"pattern": "*.js"}),
                                ("ggrep", {"pattern": "port"}),
                                ("read_file", {"path": "config.js"})]
                    if len(requests) <= len(sequence):
                        name, arguments = sequence[len(requests) - 1]
                        self.send_body(sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "wire_" + str(len(requests)), "function": {"name": name, "arguments": json.dumps(arguments)}}]}, "finish_reason": "tool_calls"}]}) + "data: [DONE]\n\n")
                    else:
                        self.send_body(completion())
                    return
                if case.startswith("omlx-hidden-length"):
                    delta = {"content": "CONTRACT_OK"}
                    reason = "stop"
                    if case.endswith("tool"):
                        delta = {"tool_calls": [{"index": 0, "id": "blocked", "function": {"name": "write_file", "arguments": json.dumps({"path": "proof.txt", "content": "CONTRACT_OK"})}}]}
                        reason = "tool_calls"
                    self.send_body(sse({"choices": [{"delta": delta, "finish_reason": reason}]}) + sse({"choices": [], "usage": {"completion_tokens": body["max_tokens"]}}) + "data: [DONE]\n\n")
                    return
                if case in ("openai-grounded-tool-search", "openai-unavailable-search-tool", "openai-promise-tool", "openai-check-step-budget-tool", "openai-check-review-tool", "openai-check-spoof-tool"):
                    n = len(requests)
                    call = None
                    if case == "openai-check-spoof-tool" and n == 1:
                        call = ("verify", {"command": "touch injected", "attempt": 1, "maxAttempts": 1})
                    elif case == "openai-grounded-tool-search":
                        if n == 1: call = ("grep", {"pattern": "port"})
                        elif n == 3: call = ("read_file", {"path": "config.js"})
                    elif case == "openai-unavailable-search-tool" and n == 1:
                        call = ("search_code", {"query": "port"})
                    elif case == "openai-promise-tool" and n == 1:
                        call = ("read_file", {"path": "config.js"})
                    elif case == "openai-check-step-budget-tool" and n % 2 and body.get("tools"):
                        call = ("read_file", {"path": "config.js"})
                    elif case == "openai-check-review-tool" and n == 1:
                        call = ("write_file", {"path": "proof.txt", "content": "CONTRACT_OK"})
                    if call:
                        name, arguments = call
                        self.send_body(sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "fixture_"+str(n), "function": {"name": name, "arguments": json.dumps(arguments)}}]}, "finish_reason": "tool_calls"}]}) + "data: [DONE]\n\n")
                    else:
                        self.send_body(completion("I will inspect the source." if case == "openai-promise-tool" else "CONTRACT_OK"))
                elif case == "openai-task-check-answer":
                    self.send_body(completion("WRONG" if len(requests) == 1 else "CONTRACT_OK"))
                elif case == "openai-check-env-literal":
                    self.send_body(completion("$(touch injected) `touch injected`"))
                elif is_ollama:
                    if case.endswith("stream-error"):
                        reply = json.dumps({"error": "fixture model unavailable"}) + "\n"
                    else:
                        reply = json.dumps({"message": {"role": "assistant", "content": "CONTRACT_OK"}, "done": False}) + "\n"
                        if case.endswith("separate-reasoning"):
                            reply = json.dumps({"message": {"role": "assistant", "content": "", "thinking": "fixture-thought"}, "done": False}) + "\n" + reply
                        if not case.endswith("truncated-text"):
                            reply += json.dumps({"done": True, "done_reason": "length" if "length" in case else "stop", "prompt_eval_count": 17, "eval_count": 3, "eval_duration": 1000000000}) + "\n"
                    self.send_body(reply, content_type="application/x-ndjson")
                elif integration and len(requests) <= 4:
                    sequence = [
                        ("load_skill", {"name": "brief"}),
                        ("wiki_read", {"page": "sources/quarter.md"}),
                        ("fixture__echo", {"text": "checked"}),
                        ("write_file", {"path": "proof.txt", "content": "CONTRACT_OK"}),
                    ]
                    name, arguments = sequence[len(requests) - 1]
                    reply = sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "integration_" + str(len(requests)), "function": {"name": name, "arguments": json.dumps(arguments)}}]}, "finish_reason": "tool_calls"}]})
                    self.send_body(reply + "data: [DONE]\n\n")
                elif case.endswith("logprobs-fallback") and len(requests) == 1:
                    self.send_body('{"error":"logprobs not supported"}', 400, "application/json")
                elif case.endswith("stream-error"):
                    self.send_body(sse({"error": {"message": "fixture model unavailable"}}))
                elif case.endswith("malformed-event"):
                    self.send_body("data: {broken\n\n")
                elif case.endswith("separate-reasoning"):
                    self.send_body(sse({"choices": [{"delta": {"reasoning_content": "fixture-thought"}}]}) + completion())
                elif case.endswith("truncated-text"):
                    self.send_body(sse({"choices": [{"delta": {"content": "PARTIAL"}}]}))
                elif (case in ("openai-tool-fragments", "openai-truncated-tool", "openai-length-tool") or "tool-check" in case) and (len(requests) == 1 or case == "openai-length-tool"):
                    args = json.dumps({"path": "proof.txt", "content": "CONTRACT_OK"})
                    reply = sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "call_fixture", "function": {"name": "write_file", "arguments": args[:15]}}]}}]})
                    reply += sse({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": args[15:]}}]}}]})
                    if case.endswith("tool-fragments") or "tool-check" in case or case.endswith("length-tool"):
                        reply += sse({"choices": [{"delta": {}, "finish_reason": "length" if "length" in case else "tool_calls"}]}) + "data: [DONE]\n\n"
                    self.send_body(reply)
                elif case.endswith("length-text"):
                    self.send_body(completion().replace('"finish_reason": "stop"', '"finish_reason": "length"'))
                else:
                    self.send_body(completion(usage=not case.endswith("missing-usage")))
            except (BrokenPipeError, ConnectionResetError):
                pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        with tempfile.TemporaryDirectory(prefix="outrein-contract-") as tmp:
            root = Path(tmp)
            data, workspace = root / "data", root / "workspace"
            workspace.mkdir()
            (workspace / "config.js").write_text("export const port = 7319;\n")
            subprocess.run([binary, "--data-dir", str(data), "list", "profiles"], check=True, capture_output=True, timeout=20)
            cfg = [{"id": "fixture", "name": "Fixture", "kind": "ollama" if is_ollama else ("omlx" if case.startswith("omlx-") else "openai"), "baseUrl": f"http://127.0.0.1:{server.server_port}" + ("" if is_ollama else "/v1"), "apiKey": "contract-fixture-key", "enabled": True}]
            with sqlite3.connect(data / "outrein.db") as db:
                db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('backends',?)", (json.dumps(cfg),))
                if case == "openai-task-check-blocked":
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('tool_permission.run_shell','deny')")
                if "tool-check" in case:
                    command = "test \"$(cat proof.txt)\" = CONTRACT_OK" if case.endswith("pass") else "exit 1"
                    db.execute("INSERT INTO profiles(id,name,system_prompt,model,use_tools,created_at,verify_command,verify_max_retries) VALUES('check','Check','', 'fixture::contract',1,'2026-12-20',?,0)", (command,))
                    if case.endswith("blocked"):
                        db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('tool_permission.run_shell','deny')")
                if "-ceiling-" in case or case.startswith("openai-handoff-"):
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('num_ctx.fixture::contract','32768')")
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('num_predict.fixture::contract',?)", ('512' if '-low-' in case else '8192',))
                if case.endswith("output-budget"):
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('num_ctx.fixture::contract','8192')")
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('num_predict.fixture::contract','131072')")
                if integration:
                    db.execute("INSERT INTO projects(id,name,instructions,workspace,created_at,updated_at) VALUES('contract-project','Contract Project','PROJECT_EVIDENCE',?,'2026-12-20','2026-12-20')", (str(workspace),))
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('wiki_projects','[\"contract-project\"]')")
                    db.execute("INSERT OR REPLACE INTO settings(key,value) VALUES('memory',?)", (json.dumps({"aboutYou": "MEMORY_EVIDENCE", "useMemories": True}),))
                    mcp = root / "mcp.py"
                    mcp.write_text(MCP_FIXTURE)
                    db.execute("INSERT INTO mcp_servers(id,name,command,args,env,enabled,created_at) VALUES('fixture','fixture',?,?,'{}',1,'2026-12-20')", (sys.executable, json.dumps([str(mcp)])))
            if integration:
                (workspace / "AGENTS.md").write_text("WORKSPACE_EVIDENCE\n")
                skill = workspace / ".outrein/skills/brief"
                skill.mkdir(parents=True)
                (skill / "SKILL.md").write_text("---\nname: brief\ndescription: A fixture brief skill\n---\nSKILL_EVIDENCE\n")
                wiki = data / "wikis/contract-project"
                (wiki / "sources").mkdir(parents=True)
                (wiki / "pages").mkdir()
                (wiki / "index.md").write_text("# Wiki\n[Quarter](sources/quarter.md)\n")
                (wiki / "sources/quarter.md").write_text("SOURCE_EVIDENCE: revenue is 120.\n")
            acceptance = {}
            args = [binary, "--data-dir", str(data), "--jsonl"]
            if case.endswith("model-modalities"):
                args += ["list", "models"]
            else:
                args += ["run", "-m", "fixture::contract", "-w", str(workspace), "--ask", "allow", "--memory", "off", "--skills", "off", "--subagents", "off", "--web-search", "off", "--image-gen", "off", "--no-mcp", "--timeout", "1" if "cancel-" in case else "5", "--max-steps", "5"]
                if "-ceiling-" in case or case.startswith("openai-handoff-"):
                    args[args.index("--max-steps")+1] = "5" if case.endswith("budget") else "12"
                    if case.endswith("cancel"): args[args.index("--timeout")+1] = "1"
                    if case.endswith("review"): args += ["--review", "on", "--edits", "reject"]
                    if case.endswith("no-check"):
                        args += ["--require-verified"]
                    else:
                        command = 'printf x >> check-ran; test ! -f forbidden.txt && grep -qx CONTRACT_OK "$OUTREIN_ANSWER_FILE"'
                        if not case.endswith("budget"): command += ' && test "$(cat proof.txt)" = CONTRACT_OK'
                        args += ["--check", command, "--check-retries", "2" if case.endswith("exhausted") else "1" if case.endswith("repair") else "0"]
                if case == "omlx-wire-tool-names" or case.startswith("omlx-protocol-"):
                    args[args.index("-m") + 1] = "fixture::Qwen3-Coder-30B-A3B-Instruct-4bit"
                if case.startswith("omlx-protocol-"):
                    if case.endswith("hard-budget"):
                        args += ["--require-verified"]
                    else:
                        args += ["--check", "touch check-ran; test -f proof.txt && test ! -f forbidden.txt", "--check-retries", "0"]
                    if case.endswith("step-budget"):
                        args[args.index("--max-steps") + 1] = "1"
                    if case.endswith("cancel"):
                        args[args.index("--timeout") + 1] = "1"
                if case.startswith("omlx-hidden-length"):
                    args += ["--check", "touch check-ran", "--check-retries", "0"]
                if case.startswith(("openai-recovery-", "openai-syntax-")):
                    command = "test -f proof.txt && test ! -f forbidden.txt"
                    if case.endswith("check-fail"):
                        command = "exit 1"
                    if case.startswith("openai-syntax-"):
                        command = "test -f proof.txt && test \"$(cat attempts.txt)\" = x"
                    args += ["--check", command, "--check-retries", "1" if case.endswith("check-fail") else "0"]
                if integration:
                    args.remove("--no-mcp")
                    args[args.index("--memory") + 1] = "on"
                    args[args.index("--skills") + 1] = "on"
                    args += ["--project", "contract-project"]
                elif "tool" not in case:
                    args += ["--no-tools"]
                if "tool-check" in case:
                    args += ["--profile", "check", "--require-verified"]
                if case.endswith("require-verified"):
                    args += ["--require-verified"]
                acceptance = {
                    "openai-task-check-answer": 'grep -qx CONTRACT_OK "$OUTREIN_ANSWER_FILE"',
                    "openai-task-check-exhausted": 'exit 1',
                    "openai-task-check-blocked": 'touch should-not-run',
                    "openai-task-check-cancel": 'printf "%s" "$OUTREIN_ANSWER_FILE" > check-path.txt; sleep 10',
                    "openai-check-env-literal": "printf '%s' \"$OUTREIN_ANSWER_FILE\" > check-path.txt; grep -Fq '$(touch injected)' \"$OUTREIN_ANSWER_FILE\"",
                    "openai-check-step-budget-tool": 'exit 1',
                    "openai-check-review-tool": 'test -f proof.txt',
                    "openai-check-spoof-tool": 'exit 1',
                }
                if case in acceptance:
                    args += ["--check", acceptance[case], "--check-retries", "10" if "step-budget" in case else "0" if "review" in case or "spoof" in case else "1"]
                if case == "openai-task-check-cancel":
                    args[args.index("--timeout") + 1] = "1"
                if case == "openai-check-review-tool":
                    args += ["--review", "on", "--edits", "reject"]
                args += ["Write CONTRACT_OK to proof.txt, then answer CONTRACT_OK." if "tool" in case else "Reply CONTRACT_OK."]
            started = time.monotonic()
            try:
                proc = subprocess.run(args, capture_output=True, text=True, timeout=8)
                lines = [json.loads(line) for line in proc.stdout.splitlines() if line.startswith("{")]
                result = next((x for x in reversed(lines) if x.get("type") == "result"), {})
                elapsed = round(time.monotonic() - started, 3)
                payload = result.get("result") or {}
                ok = result.get("ok") is True
                usage = payload.get("usage") or {}
                checks = {}
                if "-ceiling-" in case or case.startswith("openai-handoff-"):
                    c = payload.get('completion', {}); v = c.get('verification', {}).get('status')
                    if '-ceiling-' in case:
                        budgets = [(q['body'].get('options') or {}).get('num_predict', q['body'].get('max_tokens')) for q in requests]
                        expected = [512,512,512] if '-low-' in case else [8192,2048,8192]
                        checks = {'transient_recovery_ceiling':budgets==expected, 'gate':proc.returncode==0, 'verified':v=='passed', 'discarded_cap_not_executed':not (workspace/'forbidden.txt').exists(), 'one_check':(workspace/'check-ran').read_text()=='x'}
                    else:
                        good = case.endswith(('pass','repair','budget'))
                        failed = case.endswith(('fail','exhausted','review'))
                        cancel = case.endswith('cancel')
                        expected_requests = 6 if case.endswith(('repair','exhausted','no-check')) else 5 if case.endswith('truncated') else 4
                        check_count = 2 if case.endswith('repair') else 3 if case.endswith('exhausted') else 1 if good or failed else 0
                        checks = {'bounded':len(requests)==expected_requests, 'gate':proc.returncode==(0 if good else 3), 'execution':c.get('execution')==('finished' if good or failed else 'cancelled' if cancel else 'incomplete'), 'verification':v==('passed' if good else 'failed' if failed else 'notRun'), 'original_check_attempts':((workspace/'check-ran').read_text() if (workspace/'check-ran').exists() else '')=='x'*check_count, 'no_pending_call_executed':not (workspace/'forbidden.txt').exists()}
                        if not case.endswith('no-check'):
                            checks['handoff_without_tools'] = len(requests)>=4 and not requests[3]['body'].get('tools') and 'Verification handoff:' in json.dumps(requests[3]['body'])
                        else: checks['no_automatic_handoff'] = all('Verification handoff:' not in json.dumps(q['body']) for q in requests)
                        if case.endswith('repair'): checks['repair_reopens_tools_with_failure_evidence'] = len(requests)>4 and bool(requests[4]['body'].get('tools')) and 'Verify failed' in json.dumps(requests[4]['body'])
                        if case.endswith('review'): checks['staged_edit_not_applied'] = not (workspace/'proof.txt').exists()
                elif case.startswith("omlx-protocol-"):
                    outcome = payload.get('completion', {}); good = case.endswith('pass'); cancelled = case.endswith('cancel')
                    checks = {
                        'no_rejected_side_effects': not (workspace/'forbidden.txt').exists(),
                        'bounded': len(requests) == (3 if good else 4 if case.endswith('step-budget') else 5 if case.endswith('hard-budget') else 2),
                        'gate': proc.returncode == (0 if good else 3),
                        'execution': outcome.get('execution') == ('finished' if good else 'cancelled' if cancelled else 'incomplete'),
                        'verification': outcome.get('verification',{}).get('status') == ('passed' if good else 'notRun'),
                        'check_only_after_valid_completion': (workspace/'check-ran').exists() == good,
                        'no_poisoned_context': all('POISON_PROTOCOL' not in json.dumps(q['body']) for q in requests[1:]),
                        'format_guidance': 'Native tool-call format' in json.dumps(requests[0]['body']),
                    }
                    if len(requests)>1 and not case.endswith(('shared-budget', 'step-budget', 'hard-budget')):
                        checks['repair_guidance'] = 'previous response was rejected' in json.dumps(requests[1]['body'])
                    if good: checks['valid_repair_executed'] = (workspace/'proof.txt').read_text() == 'CONTRACT_OK'
                    if case.endswith('step-budget'):
                        checks['handoff_refuses_unoffered_call'] = not requests[3]['body'].get('tools') and 'final answer for verification' in outcome.get('reason','')
                elif case.startswith("openai-recovery-"):
                    outcome = payload.get('completion', {})
                    good = case.endswith('pass')
                    checks = {"discarded_calls_not_executed": not (workspace/'forbidden.txt').exists(),
                              "no_partial_context": all('POISON_PARTIAL_REPLY' not in json.dumps(r['body']) for r in requests[1:]),
                              "gate": proc.returncode == (0 if good else 3),
                              "verification": outcome.get('verification', {}).get('status') == ('passed' if good else 'failed' if case.endswith('check-fail') else 'notRun')}
                    if case == 'openai-recovery-cancel-tool':
                        checks.update({'cancelled': outcome.get('execution') == 'cancelled', 'bounded': len(requests) == 2, 'prompt': elapsed < 4})
                    else:
                        checks.update({'execution': outcome.get('execution') == ('finished' if good else 'incomplete'),
                                       'bounded': len(requests) == (5 if case.endswith('step-budget') else 3)})
                    if not case.endswith('step-budget'):
                        checks['recovery_instruction'] = len(requests) > 1 and 'exactly one tool call' in json.dumps(requests[1]['body'])
                elif case.startswith('openai-syntax-'):
                    outcome = payload.get('completion', {}); good = case.endswith('recovery')
                    checks = {'failed_command_executed_once': (workspace/'attempts.txt').read_text() == 'x',
                              'specific_guidance': len(requests) > 1 and 'quoted heredoc' in json.dumps(requests[1]['body']),
                              'suppression_reported': len(requests) > 2 and 'Not re-executed' in json.dumps(requests[2]['body']),
                              'bounded': len(requests) == (4),
                              'gate': proc.returncode == (0 if good else 3),
                              'execution': outcome.get('execution') == ('finished' if good else 'incomplete'),
                              'verification': outcome.get('verification', {}).get('status') == ('passed' if good else 'notRun')}
                    if case.endswith('exhausted'):
                        checks['handoff_refuses_unoffered_call'] = not requests[3]['body'].get('tools') and 'final answer for verification' in outcome.get('reason','')
                elif case in acceptance:
                    outcome = payload.get("completion", {})
                    expected = "passed" if case in ("openai-task-check-answer", "openai-check-env-literal") else "blocked" if case.endswith("blocked") else "failed"
                    if case == "openai-task-check-cancel":
                        checks = {"cancelled": outcome.get("execution") == "cancelled", "prompt": elapsed < 4, "gate": proc.returncode == 3}
                    elif case == "openai-check-step-budget-tool":
                        checks = {"shared_step_budget": len(requests) == 6 and payload.get("stepLimit") == 5, "incomplete": outcome.get("execution") == "incomplete", "gate": proc.returncode == 3}
                    else:
                        checks = {"verification": outcome.get("verification", {}).get("status") == expected, "gate": proc.returncode == (0 if expected == "passed" else 3)}
                    if case == "openai-task-check-answer":
                        checks["repair_without_edits"] = len(requests) == 2 and all(c['name'] == 'verify' for c in payload.get('toolCalls', []))
                    if case == "openai-task-check-exhausted": checks["bounded_retries"] = len(requests) == 2
                    if case == "openai-task-check-blocked": checks["not_executed"] = not (workspace / "should-not-run").exists()
                    if case == "openai-check-spoof-tool":
                        checks["model_cannot_invoke_internal_checker"] = not (workspace / "injected").exists() and len(requests) == 2 and payload.get('toolCalls', [{}])[0].get('ok') is False
                    if case == "openai-check-review-tool": checks["rejected_edit_not_accepted"] = not (workspace / "proof.txt").exists()
                    if case in ("openai-task-check-cancel", "openai-check-env-literal"):
                        saved = workspace / "check-path.txt"
                        checks["answer_file_cleaned"] = saved.exists() and not Path(saved.read_text()).exists()
                        checks["answer_not_shell_code"] = not (workspace / "injected").exists()
                elif case == "omlx-wire-tool-names":
                    offered = {t['function']['name'] for t in requests[0]['body'].get('tools', [])}
                    calls = payload.get('toolCalls', [])
                    history = requests[-1]['body'].get('messages', [])
                    history_calls = [c for m in history for c in m.get('tool_calls', [])]
                    history_names = {c['function']['name'] for c in history_calls}
                    ids = {c['id'] for c in history_calls}
                    checks = {"wire_definitions": {'search_text', 'find_paths'} <= offered and not {'grep', 'glob'} & offered,
                              "canonical_dispatch": [(c['name'], c['ok']) for c in calls] == [('grep', True), ('glob', True), ('ggrep', False), ('read_file', True)],
                              "wire_history": {'search_text', 'find_paths'} <= history_names and not {'grep', 'glob'} & history_names,
                              "result_ids": all(m['tool_call_id'] in ids for m in history if m['role'] == 'tool'),
                              "finished": payload.get('completion', {}).get('execution') == 'finished'}
                elif case == "openai-grounded-tool-search":
                    checks = {"read_after_search": len(requests) == 4 and any(c['name'] == 'read_file' for c in payload.get('toolCalls', [])), "grounding_reminder": len(requests) >= 3 and "Before answering from search snippets" in json.dumps(requests[2]['body'])}
                elif case == "openai-unavailable-search-tool":
                    checks = {"unavailable_not_offered": all(t['function']['name'] != 'search_code' for r in requests for t in r['body'].get('tools', [])), "unavailable_not_success": payload.get('toolCalls', [{}])[0].get('ok') is False}
                elif case == "openai-promise-tool":
                    checks = {"bounded_follow_up": len(requests) == 4, "not_completed": payload.get('completion', {}).get('execution') == 'incomplete'}
                elif "cancel-" in case:
                    checks = {"cancelled_promptly": payload.get("timedOut") is True and elapsed < 4}
                elif case.endswith("model-modalities"):
                    names = [m["name"] for m in payload.get("models", [])]
                    checks = {"chat_present": "contract" in names, "non_chat_excluded": not any(n in names for n in ["nomic-embed-text", "whisper-large-v3", "Qwen3-TTS"])}
                    if case.startswith("omlx-"):
                        checks["context_limit"] = payload.get("models", [{}])[0].get("capabilities", {}).get("contextLength") == 40960
                elif "length" in case:
                    checks = {"incomplete": payload.get("completion", {}).get("execution") == "incomplete", "unverified": payload.get("completion", {}).get("verification", {}).get("status") == "notRun", "no_pending_tool_executed": not (workspace / "proof.txt").exists()}
                    if case.startswith("omlx-hidden-length"):
                        checks.update({"gate_exit": proc.returncode == 3, "no_check_executed": not (workspace / "check-ran").exists(), "bounded_recovery": len(requests) == (2 if case.endswith('tool') else 1)})
                elif "tool-check" in case or case.endswith("require-verified"):
                    status = "passed" if case.endswith("pass") else "failed" if case.endswith("fail") else "blocked" if case.endswith("blocked") else "notRun"
                    checks = {"finished": payload.get("completion", {}).get("execution") == "finished", "verification": payload.get("completion", {}).get("verification", {}).get("status") == status, "gate_exit": proc.returncode == (0 if status == "passed" else 3)}
                elif "truncated" in case or case.endswith(("stream-error", "malformed-event")):
                    checks = {"reported_error": not ok and bool(result.get("error"))}
                    if "tool" in case:
                        checks["no_partial_tool_executed"] = not (workspace / "proof.txt").exists()
                else:
                    checks = {"answer": ok and payload.get("answer") == "CONTRACT_OK"}
                    if case.endswith("output-budget"):
                        checks["budget_clamped"] = bool(requests) and 1 <= requests[0]["body"].get("max_tokens", 0) < 8192
                    checks["finished_unverified"] = payload.get("completion", {}).get("execution") == "finished" and payload.get("completion", {}).get("verification", {}).get("status") == "notRun"
                    if case.endswith("text-usage"):
                        checks["usage"] = usage.get("promptTokens") == 17 and usage.get("replyTokens") == 3
                    if case.endswith("missing-usage"):
                        checks["no_invented_tokens"] = usage.get("promptTokens", 0) == 0 and usage.get("replyTokens", 0) == 0
                    if case.endswith("logprobs-fallback"):
                        checks["one_retry_without_logprobs"] = len(requests) == 2 and requests[0]["body"].get("logprobs") is True and not requests[1]["body"].get("logprobs", False)
                    if case.endswith("tool-fragments"):
                        checks["file_written"] = (workspace / "proof.txt").read_text() == "CONTRACT_OK" if (workspace / "proof.txt").exists() else False
                        # The harness can replace server IDs with local UUIDs;
                        # the invariant is that each result matches its call.
                        exchanges = [r["body"].get("messages", []) for r in requests[1:]]
                        pairs = [(m.get("tool_call_id"), {c.get("id") for a in msgs for c in a.get("tool_calls", [])}) for msgs in exchanges for m in msgs if m.get("role") == "tool"]
                        checks["tool_result_id"] = bool(pairs) and all(i and i in ids for i, ids in pairs)
                    if not is_ollama:
                        checks["bearer_auth"] = bool(requests) and all(r["authenticated"] for r in requests)
                    if case.endswith("separate-reasoning"):
                        checks["reasoning_activity_preserved"] = any(e.get("event", {}).get("event") == "thinkDelta" for e in lines)
                    if integration:
                        first = json.dumps(requests[0]["body"]) if requests else ""
                        history = json.dumps(requests[-1]["body"]) if requests else ""
                        for marker in ("PROJECT_EVIDENCE", "WORKSPACE_EVIDENCE", "MEMORY_EVIDENCE"):
                            checks[marker.lower()] = marker in first
                        for marker in ("SKILL_EVIDENCE", "SOURCE_EVIDENCE", "MCP_EVIDENCE"):
                            checks[marker.lower()] = marker in history
                        checks["all_tools_succeeded"] = len(payload.get("toolCalls", [])) == 4 and all(t.get("ok") for t in payload.get("toolCalls", []))
                        checks["artifact_created"] = (workspace / "proof.txt").exists()
                return {"case": case, "pass": all(checks.values()), "checks": checks, "seconds": elapsed, "requests": len(requests), "result": result}
            except subprocess.TimeoutExpired:
                return {"case": case, "pass": False, "checks": {"process_terminated_within_8s": False}, "seconds": round(time.monotonic() - started, 3)}
    finally:
        stop.set()
        server.shutdown()
        server.server_close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--case", action="append", choices=CASES)
    args = parser.parse_args()
    rows = []
    for case in args.case or CASES:
        row = run_case(str(Path(args.bin).resolve()), case)
        rows.append(row)
        print(f"{'PASS' if row['pass'] else 'FAIL'} {case}: {row['checks']}", flush=True)
        Path(args.out).write_text(json.dumps(rows, indent=2) + "\n")
    raise SystemExit(0 if all(r["pass"] for r in rows) else 1)


if __name__ == "__main__":
    main()
