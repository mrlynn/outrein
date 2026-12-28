"""Made-up `outrein probes` that ends cleanly when asked. Not Outrein's code. It tests the check."""
import json, os, sqlite3, sys, time, urllib.request, uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, "/Users/Shared/outrein-bootstrap"); sys.path.insert(0, str(Path(__file__).resolve().parent)); sys.dont_write_bytecode = True
from check_probe_stop import SUITE
say = lambda v: print(json.dumps(v), flush=True)
event = lambda n, **d: say({"type": "event", "event": {"event": n, "data": d}})
argv = sys.argv[1:]; data = Path(argv[argv.index("--data-dir") + 1])
if "list" in argv:
    data.mkdir(parents=True); db = sqlite3.connect(data / "outrein.db")
    db.executescript("CREATE TABLE settings(key PRIMARY KEY, value);CREATE TABLE probe_sessions(id,title,models,created_at);CREATE TABLE probe_results(id,session_id,probe_id,category,model,score,passed,latency_ms,tokens_per_second,output,trace_id,detail,error);CREATE TABLE prompt_tool_results(id);CREATE TABLE experiment_cards(id);")
    sys.exit()
db = sqlite3.connect(data / "outrein.db")
url = json.loads(db.execute("SELECT value FROM settings WHERE key='backends'").fetchone()[0])[0]["baseUrl"]
folder = data / "activity"; folder.mkdir(); job, session = str(uuid.uuid4()), str(uuid.uuid4())
def listed(state):
    p = folder / f"{job}.part"; p.write_text(json.dumps({"id": job, "kind": "probes", "state": state, "canStop": True})); p.rename(folder / f"{job}.json")
def look():
    if (folder / f"{job}.stop").exists(): listed("stopping"); return True
    return False
listed("running"); event("started", sessionId=session, total=5); done, cancelled = [], False
for i, (pid, cat, part, _, score) in enumerate(SUITE):
    if cancelled: break
    event("probeStarted", probeId=pid, model="fixture::fake", index=i, total=5)
    body = json.dumps({"model": "fake", "messages": [{"role": "user", "content": part}]}).encode()
    reply = ThreadPoolExecutor(1).submit(lambda: urllib.request.urlopen(url + "/api/chat", body, timeout=90).read())
    while not reply.done(): cancelled = cancelled or look(); time.sleep(0.05)
    r = {"id": str(uuid.uuid4()), "probeId": pid, "output": json.loads(reply.result())["message"]["content"], "passed": score == 1, "category": cat, "score": score}
    done.append(r); event("probeFinished", result=r)
if not cancelled:
    db.execute("INSERT INTO probe_sessions VALUES(?,?,?,?)", (session, "t", '["fixture::fake"]', "now"))
    for r in done: db.execute("INSERT INTO probe_results VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)", (r["id"], session, r["probeId"], r["category"], "fixture::fake", r["score"], r["passed"], 5, 10.0, r["output"], "trace", "", None))
    db.commit(); event("finished", session={"id": session})
say({"type": "result", "ok": True, "result": {"cancelled": True, "session": None, "card": None} if cancelled else {"session": {"id": session}, "card": None}})
sys.stdout.flush(); os._exit(0)
