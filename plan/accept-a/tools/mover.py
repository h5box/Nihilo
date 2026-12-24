"""A user's program: moves the arm with the unmodified LeRobot and writes down every goal and every reading.
usage: mover.py PORT LOG MOTION SECONDS [--naive]   the time base is the simulated clock (SIMCLOCK), so a slow computer does no harm
"""
import json, math, mmap, os, struct, sys, time, traceback
from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig
port, log, motion, seconds = sys.argv[1], open(sys.argv[2], "w"), sys.argv[3], float(sys.argv[4]); naive = "--naive" in sys.argv
J = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]
cf = open(os.environ["SIMCLOCK"], "rb"); clock = mmap.mmap(cf.fileno(), 16, access=mmap.ACCESS_READ)
sim = lambda: struct.unpack("<dd", clock[:16])[0]
def put(**k): log.write(json.dumps(dict(sim=round(sim(), 3), wall=round(time.time(), 3), **k)) + "\n"); log.flush()
WORK = [0, -20, 20, 20, 0, 30]
STEPS = {  # (second, joint, goal from then on)
    "step60": [(4, 0, 30), (6, 0, -30), (8, 1, 30), (10, 1, -30), (12, 2, -30), (14, 2, 30)],
    "outside": [(4, 0, 170), (7, 0, 0), (9, 0, -400), (12, 0, 0), (14, 0, 400), (17, 0, 0), (19, 1, 200), (21, 1, -20)],
    "jump": [(4, 0, 90), (6, 0, 0), (8, 1, 70), (10, 1, -20), (12, 2, -70), (14, 2, 20), (16, 0, 90), (16, 1, 70), (16, 2, -70), (16, 3, -70), (16, 4, 90), (16, 5, 100), (19, 0, 0), (19, 1, -20), (19, 2, 20), (19, 3, 20), (19, 4, 0), (19, 5, 10)],
}
def smooth(x): x = min(1, max(0, x)); return (1 - math.cos(math.pi * x)) / 2
def path(t, start):
    """sweep: in 3 s from where it lies to WORK, then to and fro"""
    if motion == "sweep":
        w = 2 * math.pi * 0.25 * max(0, t - 3); s = smooth(t / 3)
        a = [40, 20, 25, 20, 45, 20]
        return [p + (q - p) * s + (k * math.sin(w) if t > 3 else 0) for p, q, k in zip(start, WORK, a)]
    if motion in STEPS:
        a = list(WORK) if motion != "step60" else [-30, -30, 30, 20, 0, 30]
        a = [p + (q - p) * smooth(t / 2.5) for p, q in zip(start, a)]
        for when, joint, value in STEPS[motion]:
            if t >= when: a[joint] = value
        return a
    raise SystemExit("unknown motion")
put(event="program starts")
robot = SO101Follower(SO101FollowerConfig(port=port, id="simulated"))
try: robot.connect()
except Exception as e:
    put(event="connect failed", error=f"{type(e).__name__}: {e}"); raise
put(event="connected"); print("connected", flush=True)
start = [robot.get_observation()[f"{j}.pos"] for j in J]; put(event="start", pos=start)
t0 = sim(); print(f"moving at sim {t0:.3f}", flush=True); tick = t0; quiet = 0; bad = 0
while (t := sim() - t0) < seconds:
    goal = path(t, start)
    try:
        robot.send_action({f"{j}.pos": g for j, g in zip(J, goal)}); put(goal=[round(g, 3) for g in goal])
        if sim() >= quiet:
            w = time.time(); o = robot.get_observation(); put(pos=[round(o[f"{j}.pos"], 3) for j in J], took=round(time.time() - w, 4))
            if bad: print(f"reads again at sim {sim():.3f}", flush=True); put(event="reads again"); bad = 0
    except Exception as e:
        put(event="error", error=f"{type(e).__name__}: {e}", took=round(time.time() - w, 3))
        if naive: raise
        if not bad: print(f"first error at sim {sim():.3f}: {type(e).__name__}: {e}", flush=True)
        bad += 1; quiet = sim() + 0.5
    tick += 0.02
    if tick < sim(): tick = sim()
    while sim() < tick: time.sleep(0.001)
put(event="over"); print("over", flush=True)
try: robot.disconnect(); put(event="disconnected")
except Exception as e: put(event="disconnect failed", error=f"{type(e).__name__}: {e}"); print(f"disconnect: {type(e).__name__}: {e}")
