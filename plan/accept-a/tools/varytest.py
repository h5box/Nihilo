import json, os, pathlib, subprocess, sys
A = pathlib.Path(__file__).resolve().parent.parent; d = A / "t/p-plain"
p = subprocess.Popen(["nice", "-n", "10", "nihilo", "step"], cwd=d, env=dict(os.environ, NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}"), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
def ask(**k):
    p.stdin.write((json.dumps(k) + "\n").encode()); p.stdin.flush()
    while True:
        l = p.stdout.readline()
        if not l: raise SystemExit(p.stderr.read().decode()[-2000:])
        if l.startswith(b"{"): return json.loads(l)
h = ask(do="keep"); print({k: (v if k != "values" else [x for x in v if "qswitch" in str(x) or "qpol" in str(x)]) for k, v in h.items() if k in ("protocol", "values")}); p.stdout.readline()
N = ["VIN", "SOURCES", "SWITCHED", "VSERVO", "GATE"]
def go(t, **k): r = ask(do="step", seconds=t, volts=N, **k); print(round(r["seconds"], 4), r["volts"] if "volts" in r else r, r.get("log", "")); return r
go(0.5, set={"pc.program": 0, "supply.volts": 12}); print(ask(do="vary", values=json.loads(sys.argv[1]))); go(0.2); go(0.001, set={"estop.closed": 0}); go(0.01); go(0.1); go(0.2); go(0.5)
