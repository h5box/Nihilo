"""The arm SO-101 in MuJoCo with six servos on it, for a path that was simulated here.

    arm_referee.py <so101.xml> < {"servo": numbers of the package, "volts": .., "goals": [[s, [rad ..]] ..],
                                  "seen": [[s, [rad ..]] ..]}

The bodies are MuJoCo's. The servo is written down once more after BAM (https://github.com/Rhoban/bam):
a loop of 1 kHz on whole steps of the encoder, a goal that moves on as fast as the servo's profile
allows, a motor without inductance. What the gears lose goes to MuJoCo as dry friction that grows
with the torque they pass on, as BAM does it too.
"""
import json
import sys

import mujoco
import numpy as np

FINE = 10  # steps of MuJoCo in one of the servo
STEP = 2 * np.pi / 4096


def goal_moves(goal, inner, speed, most, change):
    """One millisecond of the profile: there in the shortest time, and not faster than `most`."""
    left = goal - inner
    n = np.floor(np.sqrt(0.25 + 2 * np.abs(left) / (change * 1e-3)) - 0.5)
    want = np.minimum((np.abs(left) / (change * 1e-3) / (n + 1) + n / 2) * change, most)
    return speed + np.clip(np.copysign(want, left) - speed, -change, change)


def play(model, servo, volts, goals, start, until):
    data = mujoco.MjData(model)
    model.opt.timestep = 1e-3 / FINE
    model.opt.integrator = mujoco.mjtIntegrator.mjINT_IMPLICITFAST
    # Links pass through each other in what this is compared with.
    model.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_CONTACT | mujoco.mjtDisableBit.mjDSBL_ACTUATION
    model.dof_armature[:] = servo["inertia"]
    kt, ohms, loss = servo["kt"], servo["ohms"], servo["loss"]
    model.dof_damping[:] = servo["viscous"] + kt * kt / ohms
    data.qpos[:] = start
    inner, inner_speed = np.array(start, float), np.zeros(6)
    goal, coming, passed = inner.copy(), list(goals), np.zeros(6)
    change = 254 * 100 * STEP * 1e-3
    path = []
    for ms in range(until):
        while coming and coming[0][0] <= ms * 1e-3:
            goal = np.array(coming.pop(0)[1])
        path.append(data.qpos.copy())
        inner_speed = goal_moves(goal, inner, inner_speed, servo["speed"], change)
        inner += inner_speed * 1e-3
        error = (np.floor(inner / STEP + 0.5) - np.floor(data.qpos / STEP + 0.5)) * STEP
        drive = kt / ohms * volts * np.clip(error * 32 * servo["gain"], -0.97, 0.97)
        for _ in range(FINE):
            # Torque that leaves the gears costs more in front of them; what comes back brings less.
            outwards = passed * data.qvel >= 0
            lost = np.abs(passed) * np.where(outwards, loss / (1 - loss), loss)
            model.dof_frictionloss[:] = servo["friction"] + lost
            data.qfrc_applied[:] = drive
            before = data.qvel.copy()
            mujoco.mj_step(model, data)
            # What the bodies ask of each servo beside its own rotor: it was the bias and the rest of the mass.
            faster = (data.qvel - before) / model.opt.timestep
            whole = np.zeros(6)
            mujoco.mj_mulM(model, data, whole, faster)
            passed = whole - servo["inertia"] * faster + data.qfrc_bias
    return np.array(path)


def main(xml):
    asked = json.load(sys.stdin)
    model = mujoco.MjModel.from_xml_path(xml)
    begin, start = asked["seen"][0]
    goals = [(t - begin, goal) for t, goal in asked["goals"]]
    looks = [int(round((t - begin) * 1000)) for t, _ in asked["seen"]]
    path = play(model, asked["servo"], asked["volts"], goals, start, looks[-1] + 1)
    ours, theirs = np.array([row for _, row in asked["seen"]]), path[looks]
    json.dump(np.degrees(np.abs(ours - theirs)).tolist(), sys.stdout)


if __name__ == "__main__":
    main(*sys.argv[1:])
