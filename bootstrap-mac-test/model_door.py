#!/usr/bin/env python3
"""The only way from the worker's account to the model servers.

    model_door.py            asks for the oMLX key, then runs until Control-C
    model_door.py --no-omlx  Ollama only

Run it in your own account. Ollama and oMLX can both reach the internet for
whoever asks: pulling models, cloud models, web search, connected tools. The
worker's firewall rules can't see that. So the worker reaches only this door,
and the door passes on only chat with the two pinned models:

    http://127.0.0.1:11500     to Ollama
    http://127.0.0.1:11501/v1  to oMLX, adding your key, which the worker never sees

It can also make room: asked at /door/alone, it takes the other pinned model out
of memory, so only one is loaded during a try.

It listens on this Mac only and keeps the key in memory. It logs the time, path,
model and result of each request, never the text, in ~/outrein-door.log.
"""
import getpass, http.client, json, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

LOG = Path.home() / "outrein-door.log"
OLLAMA = {"port": 11500, "to": 11434, "model": "qwen4:latest", "get": {"/api/version", "/api/tags", "/api/ps"},
          "post": {"/api/show": {"model", "name", "verbose"},
                   "/api/chat": {"model", "messages", "stream", "tools", "think", "keep_alive", "logprobs", "top_logprobs", "format", "options"}}}
OMLX = {"port": 11501, "to": 8000, "model": "Qwen3-Coder-30B-A3B-Instruct-4bit", "get": {"/v1/models", "/v1/models/status"},
        "post": {"/v1/chat/completions": {"model", "messages", "stream", "stream_options", "max_tokens", "temperature", "top_p", "top_k",
                                          "seed", "chat_template_kwargs", "logprobs", "top_logprobs", "tools", "response_format"}}}
lock = threading.Lock()
KEYS = {}  # port of a server that is open, and its key


def server_says(rule, method, path, body=None):
    link = http.client.HTTPConnection("127.0.0.1", rule["to"], timeout=120)
    try:
        headers = {"Content-Type": "application/json"}
        if KEYS[rule["port"]]:
            headers["Authorization"] = f"Bearer {KEYS[rule['port']]}"
        link.request(method, path, json.dumps(body) if body is not None else None, headers)
        back = link.getresponse()
        return back.status, json.loads(back.read() or b"{}")
    finally:
        link.close()


def in_memory(rule):
    """The models this server holds now, with their size in GB."""
    if rule is OLLAMA:
        status, value = server_says(rule, "GET", "/api/ps")
        found = {m["name"]: m.get("size", 0) / 1e9 for m in value["models"]} if status == 200 else None
    else:
        status, value = server_says(rule, "GET", "/v1/models/status")
        found = {m["id"]: (m.get("actual_size") or 0) / 1e9 for m in value["models"] if m["loaded"] or m.get("is_loading")} if status == 200 else None
    if found is None:
        raise ValueError(f"the model server said {status}")
    return found


def alone(rule):
    """Takes the other pinned model out of memory, and says what is still there."""
    left = {}
    for r in (OLLAMA, OMLX):
        if r["port"] not in KEYS:
            continue
        held = in_memory(r)
        if r is not rule and r["model"] in held:
            if r is OLLAMA:
                server_says(r, "POST", "/api/generate", {"model": r["model"], "keep_alive": 0})
            else:
                server_says(r, "POST", f"/v1/models/{r['model']}/unload")
            for _ in range(30):
                held = in_memory(r)
                if r["model"] not in held:
                    break
                time.sleep(1)
        left.update({name: round(size, 1) for name, size in held.items() if not (r is rule and name == r["model"])})
    return left


def why_not(rule, path, body):
    """Why this request may not pass, or None."""
    fields = rule["post"].get(path)
    if fields is None:
        return "this path is closed"
    if not isinstance(body, dict) or (body.get("model") or body.get("name")) != rule["model"] or body.get("name", rule["model"]) != rule["model"]:
        return "only the pinned model is open"
    if set(body) - fields:
        return f"closed fields: {', '.join(sorted(set(body) - fields))}"
    if any(not isinstance(t, dict) or t.get("type") != "function" or set(t) - {"type", "function"} for t in body.get("tools") or []):
        return "only plain function tools are open"
    return None


def only_pinned(rule, value):
    """A list of models with the others taken out."""
    for key in ("models", "data"):
        if isinstance(value, dict) and isinstance(value.get(key), list):
            value[key] = [m for m in value[key] if rule["model"] in (m.get("name"), m.get("id"), m.get("model"))]
    return value


def door(rule, key):
    class Door(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def note(self, status, model=""):
            with lock, open(LOG, "a") as f:
                f.write(f"{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())} {rule['port']} {self.command} {self.path[:80]!r} {str(model)[:80]!r} {status}\n")

        def answer(self, status, value):
            raw = json.dumps(value).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def ask(self, method, body=None):
            link = http.client.HTTPConnection("127.0.0.1", rule["to"], timeout=1800)
            headers = {"Content-Type": "application/json"}
            if key:
                headers["Authorization"] = f"Bearer {key}"
            link.request(method, self.path, body, headers)
            return link, link.getresponse()

        def do_GET(self):
            if self.path not in rule["get"]:
                self.note("refused")
                return self.answer(403, {"error": "this path is closed"})
            try:
                link, back = self.ask("GET")
                raw, status = back.read(), back.status
                link.close()
                value = only_pinned(rule, json.loads(raw)) if status == 200 else {"error": f"the model server said {status}"}
            except (OSError, ValueError, http.client.HTTPException):
                status, value = 502, {"error": "the model server doesn't answer"}
            self.note(status)
            self.answer(status, value)

        def do_POST(self):
            try:
                raw = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 64 << 20))
                body = json.loads(raw)
            except ValueError:
                body = None
            if self.path == "/door/alone":
                try:
                    status, value = 200, {"others": alone(rule)}
                except (OSError, ValueError, KeyError, TypeError, http.client.HTTPException) as e:
                    status, value = 502, {"error": f"can't tell what is loaded: {type(e).__name__}"}
                self.note(status)
                return self.answer(status, value)
            model = body.get("model") or body.get("name") if isinstance(body, dict) else ""
            no = why_not(rule, self.path, body)
            if no:
                self.note(f"refused, {no}", model)
                return self.answer(403, {"error": no})
            link = None
            try:
                link, back = self.ask("POST", json.dumps(body).encode())
                self.note(back.status, model)
                self.send_response(back.status)
                self.send_header("Content-Type", back.getheader("Content-Type") or "application/json")
                self.end_headers()  # HTTP/1.0: the reply ends when the connection does
                while part := back.read1(65536):
                    self.wfile.write(part)
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError):
                pass  # the program stopped listening, so the model may stop too
            except (OSError, http.client.HTTPException):
                self.note("the model server doesn't answer", model)
                if not link or not getattr(link, "sock", None):
                    self.answer(502, {"error": "the model server doesn't answer"})
            finally:
                if link:
                    link.close()

    KEYS[rule["port"]] = key
    server = ThreadingHTTPServer(("127.0.0.1", rule["port"]), Door)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        link = http.client.HTTPConnection("127.0.0.1", rule["to"], timeout=10)
        link.request("GET", "/v1/models" if key else sorted(rule["get"])[1], headers={"Authorization": f"Bearer {key}"} if key else {})
        back = link.getresponse()
        found = rule["model"] in back.read().decode(errors="replace")
        print(f"open: 127.0.0.1:{rule['port']} for {rule['model']}, " + ("found" if found else f"but NOT FOUND there (it said {back.status})"), flush=True)
    except OSError:
        print(f"open: 127.0.0.1:{rule['port']}, but nothing answers on {rule['to']} yet", flush=True)


if __name__ == "__main__":
    door(OLLAMA, None)
    if "--no-omlx" not in sys.argv:
        door(OMLX, (getpass.getpass("oMLX API key (hidden): ") if sys.stdin.isatty() else sys.stdin.readline()).strip())
    print("Leave this open while the worker works. Control-C closes the door.", flush=True)
    try:
        threading.Event().wait()
    except KeyboardInterrupt:
        print("\nClosed")
