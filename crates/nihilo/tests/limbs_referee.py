"""The arm of examples/arm-driver twice, with one row of orders: its bodies moved by `world/so101`, and by MuJoCo over `world/limbs`.

    limbs_referee.py <nihilo> <arm-driver> <so101.xml> <empty place for a project>
"""
import json
import shutil
import sys
from pathlib import Path

import mujoco
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "examples/walker"))
import device
from arm_controller import FOLDED, JOINTS, MIDDLE, STEP, packet
from nihilo_gym import Simulation
from nihilo_gym.limbs import Limbs


def orders():
    """Up from the stops, then all joints to and fro."""
    for k in range(150):
        t = k * 0.02
        up = FOLDED + (MIDDLE - FOLDED) * (1 - np.cos(min(t / 1.2, 1) * np.pi)) / 2
        sway = np.array([0.5, 0.4, 0.4, 0.4, 0.6, 0.3]) * np.sin(2 * np.pi * max(t - 1.2, 0) * 1.1)
        steps = np.round((up + sway) / STEP).astype(int) + 2048
        yield packet(254, 0x83, [42, 2] + [x for i, n in enumerate(steps, 1) for x in (i, int(n) & 255, int(n) >> 8)])


def drive(step):
    step(0.8, set={"supply.volts": 12, "pc.program": 0})
    for servo in range(1, 7):
        for register, value in ((55, 0), (21, 16), (85, 254), (41, 254), (55, 1)):
            step(0.004, send={"pc": packet(servo, 3, [register, value])})
    for order in orders():
        step(0.02, send={"pc": order})


def main(program, project, xml, place):
    text, own = [], place + "-inside"
    shutil.copytree(project, own, ignore=shutil.ignore_patterns("build"))
    with Simulation(own, program) as inside:
        inside.step(0, set={"arm.report": 5})
        drive(lambda seconds, **more: text.append(inside.step(seconds, **more)["heard"].get("arm", b"").decode()))
    rows = [[float(x) for x in line.split()] for line in "".join(text).splitlines()]

    spec = mujoco.MjSpec.from_file(xml)
    for actuator in list(spec.actuators):
        spec.delete(actuator)
    model = spec.compile()
    model.dof_damping[:], model.dof_frictionloss[:] = 0, 0
    model.dof_armature[:] = 0.023423  # `inertia` of the servo
    model.opt.timestep = 5e-4
    model.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_CONTACT
    device.write(place, np.degrees(FOLDED))
    seen, away = {}, 0.0
    with Simulation(place, program) as other:
        limbs = Limbs(other, model, JOINTS, fixed=False)

        def each(limbs):
            nonlocal away
            seen[round(other.seconds, 3)] = np.degrees(limbs.shaft)
            away = max(away, float(np.abs(np.degrees(limbs.data.qpos - limbs.shaft)).max()))

        drive(lambda seconds, **more: limbs.step(round(seconds * 1000), each=each, **more))
    pairs = [(row[1:], seen[round(row[0], 3)]) for row in rows if round(row[0], 3) in seen]
    ours, theirs = (np.array(x) for x in zip(*pairs))
    apart = np.abs(ours - theirs)
    print(json.dumps({"looks": len(pairs), "travel": np.ptp(ours, axis=0).tolist(), "most": apart.max(0).tolist(),
                      "mean": apart.mean(0).tolist(), "shaft_from_joint": away}))  # fmt: skip


if __name__ == "__main__":
    main(*sys.argv[1:])
