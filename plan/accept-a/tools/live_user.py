"""A user's program for the `--live` way: only LeRobot and the clock on the wall. usage: live_user.py PORT LOG SECONDS"""
import json, math, sys, time
from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig
port, log, seconds = sys.argv[1], open(sys.argv[2], "w"), float(sys.argv[3]); J = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]
def put(**k): log.write(json.dumps(dict(wall=round(time.time(), 3), **k)) + "\n"); log.flush()
robot = SO101Follower(SO101FollowerConfig(port=port, id="simulated")); robot.connect(); print("connected", flush=True)
start = [robot.get_observation()[f"{j}.pos"] for j in J]; put(event="start", pos=start); t0 = time.time(); bad = 0; quiet = 0; last = ""
while (t := time.time() - t0) < seconds:
    s = (1 - math.cos(math.pi * min(1, t / 8))) / 2; w = 2 * math.pi * 0.08 * max(0, t - 8)
    goal = [p + (q - p) * s + k * math.sin(w) for p, q, k in zip(start, [0, -20, 20, 20, 0, 30], [40, 15, 20, 20, 45, 20])]
    try:
        robot.send_action({f"{j}.pos": g for j, g in zip(J, goal)})
        if time.time() >= quiet:
            o = robot.get_observation(); put(goal=goal, pos=[o[f"{j}.pos"] for j in J])
            if bad: print(f"reads again after {t:.1f} s", flush=True); bad = 0
    except Exception as e:
        text = f"{type(e).__name__}: {e}"; put(event="error", error=text)
        if text != last: print(f"after {t:.1f} s: {text}", flush=True); last = text
        bad += 1; quiet = time.time() + 1
    time.sleep(0.02)
print("over", flush=True)
try: robot.disconnect(); print("disconnected", flush=True)
except Exception as e: print(f"disconnect: {type(e).__name__}: {e}", flush=True)
