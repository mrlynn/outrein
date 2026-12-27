#!/usr/bin/env python3
"""Says what this account can reach. Exit 0 only the model servers, 1 more than that.

    reach.py            internet, name lookups and every open port on this Mac
    reach.py quick      the same without the ports
"""
import errno, re, socket, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

MODELS = {11434: "Ollama", 8000: "oMLX"}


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
        # Without its own model server in the list, the list can't be trusted
        line(bool(set(ports) & set(MODELS)), f"{len(ports)} open ports on this Mac to try, a model server among them")
        for host in ("127.0.0.1", "::1"):
            with ThreadPoolExecutor(50) as pool:
                hits = [p for p, hit in zip(ports, pool.map(lambda p: connects(host, p, 2), ports)) if hit]
            line(set(hits) <= set(MODELS), f"on {host} this account reaches ports {hits or 'none'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:] == ["quick"]))
