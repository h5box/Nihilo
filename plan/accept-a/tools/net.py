"""Voltages over time in a patched copy without any program. usage: net.py DIR SECONDS DT NET,NET.. [T:stimulus=value ..]"""
import json, os, pathlib, subprocess, sys
A = pathlib.Path(__file__).resolve().parent.parent; d, T, dt, nets = A / sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), sys.argv[4].split(",")
ev = [(float(t), dict([(x.split("=")[0], float(x.split("=")[1])) for x in w.split(",")])) for t, w in (e.split(":", 1) for e in sys.argv[5:])]
p = subprocess.Popen(["nice", "-n", "10", "nihilo", "step"], cwd=d, env=dict(os.environ, NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}"), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
def ask(**k):
    p.stdin.write((json.dumps(k) + "\n").encode()); p.stdin.flush()
    while True:
        l = p.stdout.readline()
        if not l: raise SystemExit(p.stderr.read().decode()[-2000:])
        if l.startswith(b"{"): return json.loads(l)
h = ask(do="keep"); h = h if "protocol" in h else {}; 
if h: print("stimuli", [s if isinstance(s, str) else s.get("name", s) for s in h.get("stimuli", [])][:80]); p.stdout.readline()
t = 0.0; first = {"pc.program": 0, "supply.volts": 12}
print("time", *nets)
while t < T:
    s = dict(first); first = {}
    for e in list(ev):
        if t >= e[0] - 1e-9: s.update(e[1]); ev.remove(e); print("set", e[1])
    r = ask(do="step", seconds=dt, volts=nets, **({"set": s} if s else {})); 
    if "error" in r: print(r); break
    t = r["seconds"]; print(f"{t:7.4f}", *[f"{r['volts'][n]:12.7f}" for n in nets], json.dumps(r.get("log"))[:200] if r.get("log") else "")
