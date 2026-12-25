"""Bodies in MuJoCo, and everything that is in the joints here: servos, firmware, bus and supply."""

import struct

import mujoco
import numpy as np

PERIOD = 1e-3  # s between two exchanges
EARLY = 5e-6  # s before a full millisecond: the shafts have spoken, and the servos have not looked yet


class Limbs:
    """Joints a `Simulation` with a part of the package `world/limbs`, whose path is `part`, to a model of MuJoCo.

    `joints` are the names of the joints of the model in the order of the shafts. The model must have no actuators there and no
    friction, damping and armature of servos: all of that is in the servos. MuJoCo has the last word about where a joint is, and
    the shafts follow it: each millisecond the torques of the servos go to MuJoCo, and what the bodies do without them
    goes back, a millisecond later.

    `fixed`, at first, holds the first body where it is, as somebody's hand does.
    """

    def __init__(self, simulation, model, joints, part="limbs", fixed=True):
        self.simulation, self.model, self.part = simulation, model, part
        self.data = mujoco.MjData(model)
        ids = [model.joint(name).id for name in joints]
        self.places, self.speeds = model.jnt_qposadr[ids], model.jnt_dofadr[ids]
        self.fixed = fixed and model.jnt_type[0] == mujoco.mjtJoint.mjJNT_FREE
        self.steps = round(PERIOD / model.opt.timestep)
        if self.steps < 1 or abs(self.steps * model.opt.timestep - PERIOD) > 1e-9:
            raise ValueError("a millisecond has to be a whole number of steps of the model")
        self.rotor = None
        self.torque = np.zeros(len(ids))
        self.shaft = np.zeros(len(ids))  # rad, as the servos see it
        self.heard, self.answer = b"", b""
        self._first = True

    def step(self, milliseconds=1, send=None, set=None, volts=(), each=None):
        """Moves both on. The answer is that of `Simulation.step`, with all that was heard; `each` is called every
        millisecond."""
        whole = {"heard": {}, "log": []}
        for _ in range(milliseconds):
            now = self.simulation.seconds
            wait = (round(now / PERIOD) + 1) * PERIOD - EARLY - now
            out = dict(send or {})
            if self.answer:
                out[self.part] = self.answer
            answer = self.simulation.step(wait, send=out, set=set, volts=volts)
            send = set = None
            self._bodies(answer["heard"].pop(self.part, b""))
            for name, data in answer["heard"].items():
                whole["heard"][name] = whole["heard"].get(name, b"") + data
            whole["log"] += answer["log"]
            whole.update({k: v for k, v in answer.items() if k not in whole})
            if "volts" in answer:
                whole["volts"] = answer["volts"]
            if each:
                each(self)
        return whole

    def _bodies(self, said):
        model, data = self.model, self.data
        said = np.array(struct.unpack(f"<{len(said) // 8}d", said)).reshape(-1, 3)[-len(self.torque) :]
        angles, speeds, torques = said.T
        if self._first:
            data.qpos[self.places], self._first = angles, False
        else:
            self.torque = torques
            data.qfrc_applied[self.speeds] = torques
            for _ in range(self.steps):
                place = data.qpos[:7].copy()
                mujoco.mj_step(model, data)
                if self.fixed:
                    data.qpos[:7], data.qvel[:6] = place, 0
        self.shaft = angles
        # What each joint would do next if its servo gave nothing more, and what inertia it feels.
        mujoco.mj_forward(model, data)
        unit = np.zeros((len(torques), model.nv))
        unit[np.arange(len(torques)), self.speeds] = 1
        found = np.empty_like(unit)
        mujoco.mj_solveM(model, data, found, unit)
        inertia = 1 / found[np.arange(len(torques)), self.speeds]
        torque = inertia * data.qacc[self.speeds] - self.torque
        # A shaft that has gone another way is brought back within a millisecond.
        torque += inertia * (data.qvel[self.speeds] - speeds) / PERIOD
        torque += inertia * (data.qpos[self.places] - angles) / PERIOD**2 * 0.1
        rotors = model.dof_armature[self.speeds]
        self.answer = struct.pack(f"<{2 * len(torque)}d", *np.column_stack([inertia - rotors, torque]).ravel())
