"""Hold for ten minutes: does the arm sink then? A joint is blocked while the harness's own leader moves the arm; nobody presses the button."""
import json, os, pathlib, subprocess, sys, time
A = pathlib.Path(__file__).resolve().parent.parent; d = A / "t/p-plain"; out = open(A / "evidence/44-sink.csv", "w"); t0 = time.time()
p = subprocess.Popen(["nice", "-n", "10", "nihilo", "step"], cwd=d, env=dict(os.environ, NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}"), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
def ask(**k):
    p.stdin.write((json.dumps(k) + "\n").encode()); p.stdin.flush()
    while True:
        l = p.stdout.readline()
        if not l: raise SystemExit("ended")
        if l.startswith(b"{"): return json.loads(l)
ask(do="keep"); p.stdout.readline(); t = 0; first = {"supply.volts": 12, "elbow.low": 80, "arm.report": 100}; gone = False; heard = b""; said = b""; last = 0
while t < 625:
    s = dict(first); first = {}
    if t >= 1 and not gone: s["pc.go"] = 1; gone = True
    r = ask(do="step", seconds=0.1, volts=["VSERVO", "STATUS"], **({"set": s} if s else {}))
    if "error" in r: print(r); break
    t = r["seconds"]; heard += bytes.fromhex(r.get("heard", {}).get("arm", "")); said += bytes.fromhex(r.get("heard", {}).get("pc", ""))
    while b"\n" in said: line, said = said.split(b"\n", 1); print(f"{t:8.2f} pc: {line.decode(errors='replace')}", flush=True)
    while b"\n" in heard: line, heard = heard.split(b"\n", 1); out.write(line.decode() + f" {r['volts']['VSERVO']:.3f} {r['volts']['STATUS']:.2f}\n")
    if t - last >= 60: last = t; print(f"{t:8.2f} s simulated in {time.time() - t0:.0f} s", flush=True); out.flush()
print("done", t, f"{time.time() - t0:.0f} s")
