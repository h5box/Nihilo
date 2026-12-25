"""Moves the arm with LeRobot, real or simulated: python wave.py <serial port> [<id of its calibration>]"""
import math
import sys
import time

from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig

# Degrees from where the arm lies folded, two seconds there and two back; the gripper in percent of its travel.
WAY = {"shoulder_pan": 40, "shoulder_lift": 20, "elbow_flex": -25, "wrist_flex": -30, "wrist_roll": 45, "gripper": 20}
REST = 0.5  # s


def main(port, name="simulated"):
    robot = SO101Follower(SO101FollowerConfig(port=port, id=name))
    robot.connect()
    start = robot.get_observation()
    print("at the start:", {k: round(v, 1) for k, v in start.items()})
    clock, farthest = time.perf_counter(), dict(start)
    while (t := time.perf_counter() - clock) < 4 + REST:
        # It rests at the far end, so that the joints arrive there and are seen, however slow the computer looks.
        share = (1 - math.cos(math.pi * (t if t < 2 else max(2, t - REST)) / 2)) / 2
        robot.send_action({f"{joint}.pos": start[f"{joint}.pos"] + way * share for joint, way in WAY.items()})
        now = robot.get_observation()
        farthest = {k: max(v, farthest[k], key=lambda x: abs(x - start[k])) for k, v in now.items()}
        time.sleep(0.01)
    time.sleep(0.5)
    print("farthest:", {k: round(v - start[k], 1) for k, v in farthest.items()})
    print("left at the end:", {k: round(v - start[k], 1) for k, v in robot.get_observation().items()})
    robot.disconnect()


if __name__ == "__main__":
    main(*sys.argv[1:])
