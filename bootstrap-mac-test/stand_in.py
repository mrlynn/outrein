import json,sys,threading
from http.server import *
def mk(port,key):
    class H(BaseHTTPRequestHandler):
        def log_message(s,*a): pass
        def go(s,v,c=200):
            b=json.dumps(v).encode(); s.send_response(c); s.send_header("Content-Length",str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_GET(s):
            if key and s.headers.get("Authorization")!="Bearer "+key: return s.go({"error":"API key required"},401)
            s.go({"version":"0.40.26","models":[{"name":"qwen4:latest","digest":"d"},{"name":"kimi-k2.5:cloud"}],"data":[{"id":"Qwen3-Coder-30B-A3B-Instruct-4bit"},{"id":"x"}]})
        def do_POST(s):
            n=int(s.headers["Content-Length"]); b=json.loads(s.rfile.read(n))
            if key and s.headers.get("Authorization")!="Bearer "+key: return s.go({"error":"API key required"},401)
            s.go({"message":{"role":"assistant","content":"hi "+s.path},"done":True})
    threading.Thread(target=ThreadingHTTPServer(("127.0.0.1",port),H).serve_forever,daemon=True).start()
mk(11434,None); mk(8000,"k"); threading.Event().wait()
