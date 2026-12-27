"""Whether this account reaches a server of its own on a high port, over 20 tries."""
import socket, threading
good = 0
for _ in range(20):
    s = socket.create_server(("127.0.0.1", 0)); s.settimeout(3)
    def serve():
        try:
            c, _ = s.accept(); c.sendall(c.recv(100000)); c.close()
        except OSError: pass
    t = threading.Thread(target=serve); t.start()
    try:
        with socket.create_connection(s.getsockname(), timeout=2) as c:
            c.settimeout(2); c.sendall(b"x" * 1000); good += len(c.recv(100000)) > 0
    except OSError as e: print(repr(e))
    t.join(); s.close()
print("own server reached", good, "of 20")
