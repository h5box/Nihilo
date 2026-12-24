"""Section 2: five goals sent as they are, two seconds each, read back through LeRobot. usage: poses.py PORT LOG [smooth]"""
import json, math, mmap, os, struct, sys, time
from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig
port, log = sys.argv[1], open(sys.argv[2], "w"); smooth = "smooth" in sys.argv
J = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]
cf = open(os.environ["SIMCLOCK"], "rb"); clock = mmap.mmap(cf.fileno(), 16, access=mmap.ACCESS_READ); sim = lambda: struct.unpack("<dd", clock[:16])[0]
def put(**k): log.write(json.dumps(dict(sim=round(sim(), 3), wall=round(time.time(), 3), **k)) + "\n"); log.flush()
POSES = [[30, 0, 0, 0, 45, 20], [0, 80, -80, 0, 0, 50], [-60, -45, 60, -40, -90, 80], [80, 40, 10, -60, 120, 50], [-20, -80, 80, 70, 0, 5]]
robot = SO101Follower(SO101FollowerConfig(port=port, id="simulated")); robot.connect()
o = robot.get_observation(); last = [o[f"{j}.pos"] for j in J]; put(event="start", pos=last)
print(f"moving at sim {sim():.3f}", flush=True)
for n, pose in enumerate(POSES):
    t0 = sim(); tick = t0; put(event="pose", n=n, pose=pose)
    while (t := sim() - t0) < 2.0:
        s = (1 - math.cos(math.pi * min(1, t / 1.0))) / 2 if smooth else 1
        goal = [a + (b - a) * s for a, b in zip(last, pose)]
        robot.send_action({f"{j}.pos": g for j, g in zip(J, goal)}); put(goal=[round(g, 3) for g in goal])
        o = robot.get_observation(); put(pos=[round(o[f"{j}.pos"], 3) for j in J])
        tick += 0.02
        while sim() < tick: time.sleep(0.001)
    o = robot.get_observation(); r = [o[f"{j}.pos"] for j in J]; put(event="after 2 s", n=n, sent=pose, read=r); last = pose
    print(n, "sent", pose, "read", [round(x, 2) for x in r], "difference", [round(b - a, 2) for a, b in zip(pose, r)], flush=True)
robot.disconnect(); put(event="over")
