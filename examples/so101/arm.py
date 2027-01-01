"""Where the joints of an SO-101 have to be for its fingers to come straight down on something. Lengths in mm, angles in degrees as LeRobot has them."""

import math

PAN = 38.8  # ahead of the middle of the base: the axis about which the arm turns
SHOULDER = (69.2, 116.6)  # ahead, and above the table: the axis that lifts it
UPPER = (28, 112.57)  # from there to the elbow and on to the wrist, with these joints at 0: ahead and up
FORE = (134.9, 5.2)
TIP = 162.6  # from the wrist to the tips of the fingers
FIXED = 7.35  # so far behind the middle of the hand is the finger that stands still
WRIST = 95  # the most that it bends to either side
JAW = (-10, 100)  # its range, which LeRobot counts from 0 to 100


def down(x, y, height, wide, across=None):
    """Joints that hold the tips `height` above the table, on both sides of something `wide` that stands at x, y.
    `across`: the direction in which the fingers close on it, from x towards y; or that turned by 90, 180 or 270 degrees, whichever needs the least turn of the wrist."""
    asked = f"{x:.0f} {y:.0f} mm at {height:.0f} mm"
    ahead = math.atan2(y, x - PAN)
    close = ahead
    if across is not None:
        quarter = math.pi / 2
        close += (math.radians(across) - ahead + quarter / 2) % quarter - quarter / 2
    # The finger that moves is the outer one. Between the two, and not at the axis of the wrist, is the middle of what they hold.
    beside = wide / 2 - FIXED
    x, y = x - PAN - beside * math.cos(close), y - beside * math.sin(close)
    away = math.hypot(x, y) + PAN - SHOULDER[0]
    up = height + TIP - SHOULDER[1]
    upper, fore, far = math.hypot(*UPPER), math.hypot(*FORE), math.hypot(away, up)
    if not abs(upper - fore) < far < upper + fore:
        raise ValueError(f"{asked} is out of reach")
    bent = math.acos((upper**2 + far**2 - fore**2) / (2 * upper * far))
    raised = math.atan2(up, away) + bent
    lift = math.atan2(UPPER[1], UPPER[0]) - raised
    level = math.atan2(up - upper * math.sin(raised), away - upper * math.cos(raised))
    elbow = math.atan2(FORE[1], FORE[0]) - level - lift
    lift, elbow = math.degrees(lift), math.degrees(elbow)
    wrist = 90 - lift - elbow
    if abs(wrist) > WRIST:
        raise ValueError(f"{asked} is out of reach of a hand that points straight down")
    pan = math.atan2(-y, x)
    return [math.degrees(pan), lift, elbow, wrist, math.degrees(close + pan)]


def opened(degrees):
    return 100 * (degrees - JAW[0]) / (JAW[1] - JAW[0])
