"""Takes the blue block to the tray with LeRobot's own driver of the arm and its own camera: nobody tells this program where the block lies.

    python3 take.py build/live/driver/pc [5555]         while `nihilo dev --ports` and eyes.py run

LeRobot asks whether to use its calibration file: Enter. With another port, another id and a camera of its own it is a program for a real arm, whose
camera hangs elsewhere: measure EYE, and try it without a block first.
"""

import math
import pathlib
import sys
import time

import cv2
import numpy
from arm import down, opened
from lerobot.cameras.zmq import ZMQCameraConfig
from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig

JOINTS = ("shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper")
EYE, FOCUS = (250, -2.5, 592), 0.770  # mm: where the camera hangs, looking straight down; and its focal length in widths of the picture
WIDE, TRAY = 30, (190, -170)  # mm: the block, and the middle of the tray
# Degrees of the jaw: open, and a little further closed than the block lets it, at some 10. The further, the harder it presses, and a servo that takes more than its
# limit for 2 s reports that: then the board stops the whole arm.
OPEN, SHUT = 35, 7.5
ABOVE = 50  # mm: so high go the tips over what lies on the table; higher up the arm reaches less far
SPEED = 40  # degrees a second
REST = (0, -90, 85, 50, 0)  # degrees: folded, for LeRobot lets go of the arm at the end and it falls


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
        before, now = self.angles(), to
        while max(abs(a - b) for a, b in zip(before, now)) > 0.2:
            time.sleep(0.2)
            before, now = now, self.angles()

    def block(self):
        """Where something blue lies on the table, mm, and how it is turned, degrees. A picture may be older than the last move of the arm, so two have to say the same."""
        seen, place = None, None
        for _ in range(100):
            picture = self.robot.get_observation()["eye"]
            if seen is None or (picture != seen).any():
                before, place, seen = place, self.found(picture), picture
                if place and before and math.dist(place[:2], before[:2]) < 1:
                    return place
            time.sleep(0.1)
        raise SystemExit("there is no blue block on the table")

    def found(self, picture):
        picture = picture.astype(float)
        height, width, _ = picture.shape
        red, _, blue = picture.transpose(2, 0, 1)
        blue = numpy.argwhere((blue > 1.6 * red) & (blue > 0.2 * blue.mean()))
        if not len(blue):
            return None
        # Specks of blue on the black servos come from the compression of the picture: what counts is where most of it is.
        blue = blue[numpy.hypot(*(blue - numpy.median(blue, 0)).T) < 30]
        if not 300 < len(blue) < 1500:
            return None
        (down, right), _, turned = cv2.minAreaRect(blue.astype("f4"))
        scale = (EYE[2] - WIDE) / (FOCUS * width)  # mm for a pixel, at its upper side
        # Turned from down to the right in the picture is from -y to x on the table; a quarter of a turn makes no difference to a cube.
        return EYE[0] + (right - width / 2 + 0.5) * scale, EYE[1] + (height / 2 - down - 0.5) * scale, turned % 90

    def takes(self, x, y, turned):
        self.go(down(x, y, ABOVE, WIDE, turned), OPEN)
        self.go(down(x, y, 12, WIDE, turned), OPEN)
        self.go(down(x, y, 12, WIDE, turned), SHUT)
        self.go(down(x, y, ABOVE, WIDE, turned), SHUT)
        # Fingers that hold nothing close.
        return self.angles()[-1] > opened(8.7)


if __name__ == "__main__":
    arm = Arm(sys.argv[1], *map(int, sys.argv[2:3]))
    print("connected", flush=True)
    aside = down(190, -150, 120, WIDE)
    arm.go(aside, OPEN)
    x, y, turned = arm.block()
    print(f"sees the block at {x:.0f} {y:.0f} mm, turned by {turned:.0f} degrees", flush=True)
    if not arm.takes(x, y, turned):
        raise SystemExit("the fingers hold nothing")
    print("holds it", flush=True)
    arm.go(down(*TRAY, 80, WIDE), SHUT)
    arm.go(down(*TRAY, 18, WIDE), SHUT)  # the floor of the tray is 4 mm thick, and it was held 12 mm above its foot
    arm.go(down(*TRAY, 18, WIDE), OPEN)
    arm.go(down(*TRAY, 100, WIDE), OPEN)
    arm.go(REST, 0)
    arm.robot.disconnect()
