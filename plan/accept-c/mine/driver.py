"""Drives `nihilo step` on one machine and works off experiments from a queue directory, one after the other.
usage: driver.py PROJECT_DIR QUEUE_DIR OUT_DIR"""
import json, math, os, subprocess, sys, time, traceback, glob

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # beside it: bin/nihilo, examples/
proj, queue, outdir = sys.argv[1:4]
DEG = 180 / math.pi
os.makedirs(outdir, exist_ok=True)


class Arm:
    def __init__(self, proj):
        env = dict(os.environ, NIHILO_CACHE=ROOT + "/cache", NIHILO_PYTHON=os.environ.get("NIHILO_PYTHON", "python3"))
        self.p = subprocess.Popen([ROOT + "/bin/nihilo", "-C", proj, "step"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=open(outdir + "/stderr.txt", "a"), text=True, env=env)
        self.names = json.loads(self.p.stdout.readline())
        json.dump(self.names, open(outdir + "/names.json", "w"), indent=1)
        self.t = 0.0
        self.kept = {}
        self.log = sys.stdout
        self.volts = []
        self.rows = []

    def ask(self, **r):
        self.p.stdin.write(json.dumps(r) + "\n")
        self.p.stdin.flush()
        a = json.loads(self.p.stdout.readline())
        if "error" in a:
            self.say("ERROR " + json.dumps(a["error"])[:600] + "  for " + json.dumps(r)[:300])
        if "seconds" in a:
            self.t = a["seconds"]
        return a

    def say(self, text):
        print(text, file=self.log, flush=True)

    def keep(self, name):
        self.kept[name] = (self.ask(do="keep").get("kept"), self.t)
        self.say(f"-- kept {name} at {self.t*1000:.1f} ms")

    def back(self, name):
        self.ask(do="back", to=self.kept[name][0])
        self.t = self.kept[name][1]
        self.rows = []
        self.say(f"-- back to {name} at {self.t*1000:.1f} ms")

    def touch(self, **k):
        return self.ask(do="touch", **k)

    def run(self, seconds, every=0.002, text=None, set=None, show=0.02, terminal="hub/pc"):
        """goes on for `seconds`; samples `every`, prints a line each `show`; keeps all samples in self.rows"""
        n = max(1, int(round(seconds / every)))
        first = True
        shown = self.t
        for k in range(n):
            r = dict(do="step", seconds=every, volts=self.volts)
            if first:
                if text is not None:
                    r["send"] = {terminal: text.encode().hex()}
                    self.say(f"{self.t*1000:8.1f} ms > {text!r}")
                if set:
                    r["set"] = set
                    self.say(f"{self.t*1000:8.1f} ms set {set}")
                first = False
            a = self.ask(**r)
            if "error" in a:
                return a
            for who, h in a.get("heard", {}).items():
                for line in bytes.fromhex(h).decode(errors="replace").splitlines():
                    self.say(f"{self.t*1000:8.1f} ms {who} < {line}")
            for l in a.get("log", []):
                self.say(f"{self.t*1000:8.1f} ms log: {l}")
            self.rows.append((self.t, {j: (v["angle"] * DEG, v["speed"] * DEG, v["torque"]) for j, v in a["joints"].items()}, dict(a.get("volts", {}))))
            if show and self.t - shown >= show - 1e-9:
                shown = self.t
                self.line()
        return a

    def line(self):
        t, j, v = self.rows[-1]
        s = " ".join(f"{n[:4]}{a:7.2f}/{w:6.0f}/{q:5.2f}" for n, (a, w, q) in j.items())
        s2 = " ".join(f"{n}={x:.2f}" for n, x in v.items())
        self.say(f"{t*1000:8.1f} ms {s} {s2}")

    def worst(self, since=0.0):
        """largest speed and torque of each joint since a time"""
        rows = [r for r in self.rows if r[0] >= since]
        for n in rows[0][1]:
            t, w = max(((r[0], r[1][n][1]) for r in rows), key=lambda x: abs(x[1]))
            t2, q = max(((r[0], r[1][n][2]) for r in rows), key=lambda x: abs(x[1]))
            a = [r[1][n][0] for r in rows]
            self.say(f"   {n:9s} fastest {w:7.1f} deg/s ({w/DEG:6.2f} rad/s) at {t*1000:.1f} ms; most {q:6.2f} Nm at {t2*1000:.1f} ms; "
                     f"angle {a[0]:.2f} -> {a[-1]:.2f}, from {min(a):.2f} to {max(a):.2f}")

    def dump(self, name):
        with open(f"{outdir}/{name}.csv", "w") as f:
            js = list(self.rows[0][1])
            vs = sorted({k for r in self.rows for k in r[2]})
            f.write("t," + ",".join(f"{j}_deg,{j}_degs,{j}_nm" for j in js) + "".join("," + v for v in vs) + "\n")
            for t, j, v in self.rows:
                f.write(f"{t:.6f}," + ",".join(f"{a:.4f},{w:.3f},{q:.4f}" for a, w, q in j.values()) + "".join(f",{v.get(k, float('nan')):.4f}" for k in vs) + "\n")


if __name__ == "__main__":
    t0 = time.time()
    arm = Arm(proj)
    print("ready after", round(time.time() - t0), "s", flush=True)
    done = set()
    state = {"arm": arm, "math": math, "DEG": DEG}
    while not os.path.exists(queue + "/END"):
        todo = [f for f in sorted(glob.glob(queue + "/*.py")) if f not in done]
        if not todo:
            time.sleep(1)
            continue
        f = todo[0]
        done.add(f)
        name = os.path.basename(f)[:-3]
        arm.log = open(f"{outdir}/{name}.txt", "w")
        w0, s0 = time.time(), arm.t
        try:
            exec(compile(open(f).read(), f, "exec"), state)
        except Exception:
            arm.say(traceback.format_exc())
        arm.say(f"== {name}: {time.time()-w0:.0f} s of the clock")
        arm.log.close()
        print("done", name, round(time.time() - w0), "s", flush=True)
    arm.p.stdin.close()
    arm.p.wait()
