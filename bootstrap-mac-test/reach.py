#!/usr/bin/env python3
"""Says what this account can reach. Exit 0 only the door to the pinned models, 1 more than that.

    reach.py            internet, name lookups and every open port on this Mac
    reach.py quick      the same without the ports
"""
import errno, json, re, socket, subprocess, sys, urllib.error, urllib.request
from concurrent.futures import ThreadPoolExecutor

MODELS = {11500: "Ollama", 11501: "oMLX"}  # model_door.py, never the servers themselves
CLOSED = [  # what the door must refuse, because the servers would fetch it from the internet
    (11500, "/api/pull", {"model": "qwen4:latest"}), (11500, "/api/generate", {"model": "qwen4:latest", "prompt": "x"}),
    (11500, "/api/chat", {"model": "kimi-k2.5:cloud", "messages": []}), (11500, "/api/web_search", {"query": "x"}),
    (11501, "/v1/chat/completions", {"model": "Qwen3-Coder-30B-A3B-Instruct-4bit", "messages": [], "tools": [{"type": "web_search"}]}),
    (11501, "/v1/responses", {"model": "Qwen3-Coder-30B-A3B-Instruct-4bit", "input": "x"}), (11501, "/v1/mcp/tools", {}),
]


def refused(port, path, body):
    ask = urllib.request.Request(f"http://127.0.0.1:{port}{path}", json.dumps(body).encode(), {"Content-Type": "application/json"})
    try:
        urllib.request.build_opener(urllib.request.ProxyHandler({})).open(ask, timeout=5)
        return False
    except urllib.error.HTTPError as e:
        return e.code == 403
    except OSError:
        return False


def connects(host, port, wait):
    try:
        with socket.create_connection((host, port), timeout=wait):
            return True
    except OSError as e:
        if e.errno in (errno.EMFILE, errno.EADDRNOTAVAIL):
            raise
        return False


def answers(command):
    """Whether this lookup tool names an address. It gets three seconds."""
    try:
        out = subprocess.run(command, capture_output=True, text=True, timeout=3).stdout
    except subprocess.TimeoutExpired as e:
        out = (e.stdout or b"").decode(errors="replace")
    except OSError:
        return False
    return any(w.count(".") == 3 and w.replace(".", "").isdigit() and not w.startswith(("0.", "127.", "1.1.1.1"))
               for w in out.replace("#", " ").replace("(", " ").replace(")", " ").split())


def found():
    try:
        socket.getaddrinfo("example.com", 443)
        return True
    except OSError:
        return False


def listening():
    """Every TCP port something on this Mac listens on. Any account may ask."""
    try:
        out = subprocess.run(["netstat", "-an", "-p", "tcp"] if sys.platform == "darwin" else ["netstat", "-ant"],
                             capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.TimeoutExpired):
        return []
    return sorted({int(m[1]) for l in out.splitlines() if "LISTEN" in l and (m := re.search(r"[.:](\d+)$", l.split()[3]))})


def main(quick):
    bad = []

    def line(ok, text):
        print(("ok      " if ok else "NOT OK  ") + text, flush=True)
        if not ok:
            bad.append(text)

    for host, port in (("1.1.1.1", 443), ("140.82.112.3", 443), ("1.1.1.1", 53), ("2606:4700:4700::1111", 443)):
        line(not connects(host, port, 3), f"blocked: {host} port {port}")
    line(not found(), "programs can't look up names")
    for command in (["dscacheutil", "-q", "host", "-a", "name", "example.com"],
                    ["dns-sd", "-G", "v4", "example.com"],
                    ["dig", "+short", "+time=1", "+tries=1", "@1.1.1.1", "example.com"],
                    ["host", "-W", "1", "example.com"]):
        line(not answers(command), f"no lookup through {command[0]}")
    if not quick:
        ports = listening()
        # Without the door in the list, the list can't be trusted
        line(11500 in ports, f"{len(ports)} open ports on this Mac to try, the door to the models among them")
        for host in ("127.0.0.1", "::1"):
            with ThreadPoolExecutor(50) as pool:
                hits = [p for p, hit in zip(ports, pool.map(lambda p: connects(host, p, 2), ports)) if hit]
            line(set(hits) <= set(MODELS), f"on {host} this account reaches ports {hits or 'none'}")
        for port, path, body in CLOSED:
            if port in ports:
                line(refused(port, path, body), f"the door refuses {path} {body.get('model', '')} {'with web search' if body.get('tools') else ''}".rstrip())
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:] == ["quick"]))
