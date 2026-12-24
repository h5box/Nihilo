"""A biped of ten bus servos, as a model of MuJoCo, and the plain gait that it walks with.

The robot is our own: legs of plates and STS3215, 55 g each, board, computer and battery in the body. Its masses are those of
such parts, estimated but for the servos. `robot(12)` can turn its legs about the upright as well, `robot(14)` has a head
on two joints.

The gait knows no sensor. The centre of mass swings from foot to foot as an inverted pendulum of constant height does, the
pressure under the foot that stands stays in its middle, and the angles of the joints follow from where body and feet shall be.
"""
import math

import numpy as np

HIP = 0.045  # m, from the middle to each leg
THIGH = 0.09
SHANK = 0.09
ANKLE = 0.035  # from the sole to the axes of the ankle
G = 9.81
LEG = ["hip_roll", "hip_pitch", "knee", "ankle_pitch", "ankle_roll"]
SERVO = 'type="box" size="0.0226 0.0124 0.0175" mass="0.055"'


def names(joints=10):
    leg = (["hip_yaw"] if joints >= 12 else []) + LEG
    return [f"{side}_{j}" for side in ("left", "right") for j in leg] + (["neck", "head"] if joints >= 14 else [])


def _leg(side, yaw, sole):
    y = HIP if side == "left" else -HIP
    joint = lambda name, axis, low, high: f'<joint name="{side}_{name}" axis="{axis}" range="{low} {high}"/>'
    turn = joint("hip_yaw", "0 0 1", -0.6, 0.6) if yaw else ""
    more = f'<body name="{side}_yoke" pos="0 {y} 0">{turn}<geom {SERVO} pos="0 0 0.02"/>' if yaw else ""
    return f"""
      {more}
      <body name="{side}_hip" pos="0 {0 if yaw else y} 0">
        {joint("hip_roll", "1 0 0", -0.6, 0.6)}
        <geom {SERVO} pos="-0.03 0 0"/>
        <body name="{side}_thigh">
          {joint("hip_pitch", "0 1 0", -1.6, 1.6)}
          <geom {SERVO} pos="0 0 -0.03"/>
          <geom type="box" size="0.012 0.018 0.04" pos="0 0 -0.045" mass="0.025"/>
          <body name="{side}_shank" pos="0 0 {-THIGH}">
            {joint("knee", "0 1 0", 0, 2.2)}
            <geom {SERVO} pos="0 0 0"/>
            <geom type="box" size="0.012 0.018 0.04" pos="0 0 -0.045" mass="0.025"/>
            <body name="{side}_ankle" pos="0 0 {-SHANK}">
              {joint("ankle_pitch", "0 1 0", -1.4, 1.4)}
              <geom {SERVO} pos="0 0 0"/>
              <body name="{side}_foot">
                {joint("ankle_roll", "1 0 0", -0.6, 0.6)}
                <geom {SERVO} pos="-0.03 0 0"/>
                <geom name="{side}_sole" class="sole" type="box" size="0.055 {sole} 0.004" pos="0.01 0 {0.004 - ANKLE}" mass="0.03"/>
              </body>
            </body>
          </body>
        </body>
      </body>
      {"</body>" if yaw else ""}"""


def robot(joints=10, actuators=True, load=0.0, sole=0.03):
    """The model. With `actuators` the servos of the MuJoCo Menagerie's SO-101 for a P of 16, the same STS3215.
    `load`: kg on top of it. `sole`: half the width of a foot, m."""
    head = f"""
      <body name="neck" pos="0.02 0 0.13"><joint name="neck" axis="0 0 1" range="-1 1"/><geom {SERVO}/>
        <body name="head" pos="0 0 0.03"><joint name="head" axis="0 1 0" range="-0.8 0.8"/>
          <geom {SERVO}/><geom type="box" size="0.03 0.03 0.02" pos="0.03 0 0.02" mass="0.08"/></body></body>"""
    drives = "".join(f'<position name="{n}" joint="{n}" kp="998.22" kv="2.731" forcerange="-2.94 2.94"/>' for n in names(joints))
    return f"""<mujoco model="walker">
  <compiler angle="radian"/>
  <option timestep="0.001" integrator="implicitfast" cone="elliptic" impratio="10"/>
  <default>
    <joint {'damping="0.60" frictionloss="0.052" armature="0.028"' if actuators else ''}/>
    <geom contype="0" conaffinity="0"/>
    <default class="sole"><geom contype="1" conaffinity="1" friction="0.8" solref="0.008 1"/></default>
  </default>
  <worldbody>
    <geom name="floor" class="sole" type="plane" size="5 5 0.1"/>
    <body name="body" pos="0 0 0.21">
      <freejoint/>
      <geom type="box" size="0.035 0.06 0.045" pos="0 0 0.07" mass="0.25"/>
      <geom name="battery" type="box" size="0.05 0.017 0.0125" pos="0 0 0.05" mass="0.18"/>
      {f'<geom name="load" type="box" size="0.03 0.05 0.03" pos="0 0 0.145" mass="{load}"/>' if load else ""}
      {_leg("left", joints >= 12, sole)}
      {_leg("right", joints >= 12, sole)}
      {head if joints >= 14 else ""}
    </body>
  </worldbody>
  <actuator>{drives if actuators else ""}</actuator>
</mujoco>"""


def leg_angles(foot):
    """Joints of a leg whose sole is flat on the ground under a body that is upright: from the hip to the ankle, m."""
    x, y, z = foot
    length = min(math.sqrt(x * x + y * y + z * z), THIGH + SHANK - 1e-4)
    knee = math.pi - math.acos((THIGH**2 + SHANK**2 - length**2) / (2 * THIGH * SHANK))
    roll = math.atan2(y, -z)
    pitch = math.asin(-x / length) - math.asin(SHANK * math.sin(knee) / length)
    return [roll, pitch, knee, -pitch - knee, -roll]


class Gait:
    """Angles of all joints at each time."""

    def __init__(self, joints=10, length=0.03, period=0.45, height=0.165, lift=0.015, hold=1.0, com=0.03, middle=0.01):
        self.joints, self.length, self.period = joints, length, period
        self.height, self.lift, self.hold = height, lift, hold
        # Centre of mass above the axes of the hips, and of the sole before the ankle.
        self.pull = math.sqrt(G / (height + ANKLE + com))
        self.middle = middle
        self.double = 0.2  # share of a step during which both feet stand

    def begins(self):
        return self.hold

    def swing(self, t):
        """(step number, share of that step) at `t`; before the first step number 0."""
        s = (t - self.hold) / self.period
        return (0, 0.0) if s < 0 else (int(s) + 1, s % 1)

    def feet(self, t):
        """Body in the plane and both feet, in the world: x, y, z of the axes of the ankles above their place on the ground."""
        step, share = self.swing(t)
        half, w, T = self.length / 2, self.pull, self.period
        if step == 0:
            # Sideways into the swing that the first step begins with: over the middle, at rest till then.
            return (0.0, 0.0), {"left": (0.0, 0.0), "right": (0.0, 0.0)}
        stands = "left" if step % 2 == 0 else "right"
        sign = 1 if stands == "left" else -1
        at = self.length * (step - 1)
        tau = (share - 0.5) * T
        y = sign * HIP * (1 - math.cosh(w * tau) / math.cosh(w * T / 2))
        x = at + half * math.sinh(w * tau) / math.sinh(w * T / 2)
        if step == 1:
            x = at + half * share * share * (3 - 2 * share) - 0  # from standing still
        s = min(max((share - self.double / 2) / (1 - self.double), 0), 1)
        way = s * s * (3 - 2 * s)
        behind = at - self.length if step > 1 else at
        swings = behind + (at + self.length - behind) * way
        up = self.lift * math.sin(math.pi * s) ** 2
        other = "right" if stands == "left" else "left"
        return (x, y), {stands: (at, 0.0), other: (swings, up)}

    def angles(self, t):
        (x, y), feet = self.feet(t)
        out = []
        for side, hip in (("left", HIP), ("right", -HIP)):
            fx, up = feet[side]
            leg = leg_angles((fx - x - self.middle, -y, up - self.height))
            out += ([0.0] if self.joints >= 12 else []) + leg
        return np.array(out + ([0.0, 0.0] if self.joints >= 14 else []))
