"""Runs pilot_run.py in a terminal of its own and answers its question.  drive.py ANSWER [WAIT]"""
import os, pty, select, sys, time
answer, wait = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 0
pid, fd = pty.fork()
if not pid: os.execvp("python3", ["python3", "/Users/Shared/outrein-bootstrap/pilot/pilot_run.py"])
seen, asked = b"", False
while True:
    if select.select([fd], [], [], 1)[0]:
        try: got = os.read(fd, 4096)
        except OSError: break
        if not got: break
        os.write(1, got); seen += got
    if not asked and b"y or n" in seen:
        asked = True; time.sleep(wait); os.system("ps -axo stat,command | grep 'outrein goal' | grep -v grep | cut -c1-60"); os.write(fd, answer.encode() + b"\n")
print("exit", os.WEXITSTATUS(os.waitpid(pid, 0)[1]))
