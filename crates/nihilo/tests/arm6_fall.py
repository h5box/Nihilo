"""How hard examples/arm6 comes down when nothing drives it any more, in MuJoCo.

    arm6_fall.py <arm6.xml of `nihilo motion`>

Three ways to let go: at rest 10 degrees beside upright, for at 5 the friction holds it, on the way to a pose, stretched out level. The big joints turn as freely as their
gears let them, the servos of the wrist stay where they are: their own gears hold a hand of 0.2 kg. The table is the plane on
which the foot stands. No stop at the end of a range is in the way, for the arm has none of metal.
"""
import json
import sys

import mujoco
import numpy as np

from arm6_referee import BACKWARDS, DAMPING, FORWARDS, FRICTION

STEP = 1e-4  # s
# Of the shoulder and the elbow at first, in degrees and rad/s. The second is that of the scenario `stop` when the button is pressed.
STARTS = {"upright": [10, 0, 0, 0], "moving": [9, -10, 0.86, -1.08], "level": [90, 0, 0, 0]}


def fall(xml, lean, bend, shoulder, elbow):
    spec = mujoco.MjSpec.from_file(xml)
    for joint in spec.joints:
        joint.limited = mujoco.mjtLimited.mjLIMITED_FALSE
        if joint.name in ("nod", "aside", "roll"):
            joint.frictionloss = 100
    m = spec.compile()
    m.opt.timestep = STEP
    big = [m.joint(n).id for n in ("turn", "shoulder", "elbow")]
    m.dof_damping[big] = DAMPING
    d = mujoco.MjData(m)
    d.qpos[1], d.qpos[2], d.qvel[1], d.qvel[2] = np.radians(lean), np.radians(bend), shoulder, elbow
    grip = m.body("grip").id
    # What meets the table first is the end of the hand or the drive of the elbow, 55 mm around its axis.
    while d.time < 3:
        # Teeth that lose a share of the torque by rubbing.
        teeth = -np.sign(d.qvel[big]) * FRICTION - DAMPING * d.qvel[big] - (m.dof_armature * d.qacc)[big]
        lost = np.where(teeth * d.qvel[big] > 0, 1 - FORWARDS, (1 - BACKWARDS) / BACKWARDS) * np.abs(teeth)
        m.dof_frictionloss[big] = FRICTION + lost
        mujoco.mj_step(m, d)
        if min(d.xpos[grip][2], d.body("fore").xpos[2] - 0.055) <= 0:
            break
    else:
        return None
    speed = np.zeros(6)
    mujoco.mj_objectVelocity(m, d, mujoco.mjtObj.mjOBJ_BODY, grip, speed, 0)
    momentum = np.zeros(m.nv)
    mujoco.mj_mulM(m, d, momentum, d.qvel)
    whole = d.qvel @ momentum / 2
    rotors = (m.dof_armature * d.qvel**2).sum() / 2
    return {
        "seconds": round(d.time, 3),
        "speed": round(float(np.linalg.norm(speed[3:])), 2),
        "bodies": round(float(whole - rotors), 2),
        "rotors": round(float(rotors), 2),
        "joints": np.degrees(np.abs(d.qvel[1:3])).round().tolist(),
        "angles": np.degrees(d.qpos[1:3]).round(1).tolist(),
    }


print(json.dumps({name: fall(sys.argv[1], *start) for name, start in STARTS.items()}))
