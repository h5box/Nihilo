import json, subprocess, sys, time
p = subprocess.Popen(["nice","-n","10","nihilo","step"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
def rd():
    while True:
        l = p.stdout.readline()
        if not l: return None
        try: return json.loads(l)
        except ValueError: print("TEXT", l.rstrip())
hello = rd(); print(sorted(hello))
def do(**k):
    t = time.time(); p.stdin.write(json.dumps(k) + "\n"); p.stdin.flush(); r = rd(); return r, time.time() - t
for req in (dict(do="step", seconds=0.001, set={"pc.program":0,"supply.volts":12,"arm.report":10}, volts=["VSERVO","V3V3"]),
            dict(do="step", seconds=0.5, volts=["VSERVO","V3V3"]),
            dict(do="step", seconds=0.05, volts=["VSERVO"], send={"pc":[255,255,1,2,1,251]}),
            dict(do="step", seconds=0.05, volts=["VSERVO"], send={"pc":"\u00ff\u00ff\u0001\u0002\u0001\u00fb"}),
            dict(do="step", seconds=0.02, volts=["VSERVO"]),
            dict(do="step", seconds=0.5, volts=["VSERVO"])):
    r, w = do(**req); print(round(w, 3), "s wall:", json.dumps(req)[:140], "->", json.dumps(r)[:900])
p.stdin.close(); p.wait(10)
