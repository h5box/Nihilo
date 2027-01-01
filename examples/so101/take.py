"""Takes the blue block to the tray with LeRobot's own driver of the arm and its own camera: nobody tells this program where the block lies.

    python3 take.py build/live/driver/pc [5555]         while `nihilo dev --ports` and eyes.py run

LeRobot asks whether to use its calibration file: Enter. With another port, another id and a camera of its own it is a program for a real arm, whose
camera hangs elsewhere: measure EYE, and try it without a block first.
"""

import pathlib
import sys
import time

import numpy
from arm import down, opened
from lerobot.cameras.zmq import ZMQCameraConfig
from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig

JOINTS = ("shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper")
EYE, FOCUS = (250, -2.5, 592), 0.770  # mm: where the camera hangs, looking straight down; and its focal length in widths of the picture
WIDE, TRAY = 30, (190, -170)  # mm: the block, and the middle of the tray
SPEED = 40  # degrees a second


class Arm:
    def __init__(self, port, pictures=5555):
        eye = ZMQCameraConfig(server_address="127.0.0.1", port=pictures, camera_name="eye", width=640, height=360, fps=5)
        here = pathlib.Path(__file__).parent / "calibration"
        self.robot = SO101Follower(SO101FollowerConfig(port=port, id="simulated", calibration_dir=here, cameras={"eye": eye}))
        self.robot.connect()
        self.at = self.angles()

    def angles(self):
        now = self.robot.get_observation()
        return [now[f"{joint}.pos"] for joint in JOINTS]

    def go(self, joints, jaw):
        """All joints arrive together, and it waits until they are there."""
        to, start = [*joints, opened(jaw)], self.at
        steps = max(1, round(max(abs(b - a) for a, b in zip(start, to)) / SPEED / 0.05))
        for n in range(1, steps + 1):
            self.at = [a + (b - a) * n / steps for a, b in zip(start, to)]
            self.robot.send_action({f"{joint}.pos": v for joint, v in zip(JOINTS, self.at)})
            time.sleep(0.05)
        last = self.angles()
        while max(abs(a - b) for a, b in zip(last, last := self.angles())) > 0.2:
            time.sleep(0.2)

    def block(self):
        """Where something blue lies on the table, mm."""
        time.sleep(1)  # for a picture that was taken after the arm stood still
        picture = self.robot.get_observation()["eye"].astype(float)
        height, width, _ = picture.shape
        red, _, blue = picture.transpose(2, 0, 1)
        down, right = numpy.nonzero((blue > 1.6 * red) & (blue > 0.2 * blue.mean()))
        if not 200 < len(down) < 5000:
            raise SystemExit(f"{len(down)} pixels are blue: that is no block")
        scale = (EYE[2] - WIDE) / (FOCUS * width)  # mm for a pixel, at its upper side
        return EYE[0] + (right.mean() - width / 2 + 0.5) * scale, EYE[1] + (height / 2 - down.mean() - 0.5) * scale

    def takes(self, x, y):
        self.go(down(x, y, 80, WIDE), 35)
        self.go(down(x, y, 12, WIDE), 35)
        self.go(down(x, y, 12, WIDE), -5)
        self.go(down(x, y, 80, WIDE), -5)
        # Fingers that hold nothing close.
        return self.angles()[-1] > opened(5)


if __name__ == "__main__":
    arm = Arm(sys.argv[1], *map(int, sys.argv[2:3]))
    print("connected", flush=True)
    aside = down(190, -150, 120, WIDE)
    arm.go(aside, 35)
    x, y = arm.block()
    print(f"sees the block at {x:.0f} {y:.0f} mm", flush=True)
    if not arm.takes(x, y):
        raise SystemExit("the fingers hold nothing")
    print("holds it", flush=True)
    arm.go(down(*TRAY, 80, WIDE), -5)
    arm.go(down(*TRAY, 50, WIDE), 35)
    arm.go(down(*TRAY, 120, WIDE), 35)
    arm.robot.disconnect()
