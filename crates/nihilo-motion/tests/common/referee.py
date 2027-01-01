"""What MuJoCo makes of a robot. Reads one JSON object, writes one.

[{"xml": .., "ask": [..]}, ..], each question an object with "what" and what it needs; answers in the
same order.
"""
import json
import sys

import mujoco
import numpy as np


def place(m, d, q):
    mujoco.mj_resetData(m, d)
    for name in ("qpos", "qvel", "qfrc_applied"):
        if name in q:
            getattr(d, name)[:] = q[name]
    for body, wrench in q.get("push", {}).items():
        d.xfrc_applied[m.body(body).id] = wrench


def apply(m, d, acts):
    # Forces on a point of a body, along the world, and torques about an axis that turns with it.
    d.qfrc_applied[:] = 0
    mujoco.mj_forward(m, d)
    for a in acts:
        if a["from"] <= d.time + 1e-9 < a["until"]:
            body = m.body(a["body"]).id
            turn = d.xmat[body].reshape(3, 3)
            point = d.xpos[body] + turn @ np.array(a["point"], float)
            force, torque = np.array(a["force"], float), turn @ np.array(a["torque"], float)
            mujoco.mj_applyFT(m, d, force, torque, point, body, d.qfrc_applied)


def answer(m, d, q):
    what = q["what"]
    if what == "model":
        return {"nq": m.nq, "nv": m.nv, "mass": m.body_mass[1:].tolist(), "names": [m.body(i).name for i in range(1, m.nbody)]}
    place(m, d, q)
    if what == "acceleration":
        mujoco.mj_forward(m, d)
        return d.qacc_smooth.tolist()
    if what == "poses":
        mujoco.mj_kinematics(m, d)
        return {"at": d.xpos[1:].tolist(), "turn": d.xquat[1:].tolist(), "sites": d.site_xpos.tolist()}
    if what == "held":
        # Torque that holds everything still, without friction and stops.
        mujoco.mj_forward(m, d)
        return (d.qfrc_bias - d.qfrc_passive).tolist()
    if what == "distances":
        # From the first solid to every other one.
        m.opt.ccd_tolerance, m.opt.ccd_iterations = 1e-12, 500
        mujoco.mj_kinematics(m, d)
        return [mujoco.mj_geomDistance(m, d, 0, i, 100.0, None) for i in range(1, m.ngeom)]
    if what == "touching":
        mujoco.mj_fwdPosition(m, d)
        of = [[int(m.geom_bodyid[g]) for g in c.geom] + [int(g) for g in c.geom] for c in d.contact if c.dist < 0]
        return sorted({(m.body(a).name, m.body(b).name) for a, b, _, _ in of})
    if what == "inertia":
        mujoco.mj_forward(m, d)
        full = np.zeros((m.nv, m.nv))
        mujoco.mj_fullM(m, d, full)
        return np.diag(full).tolist()
    if what == "touching path":
        # Everything of the file, contacts as well, by friction as hard as it goes. What is asked: each body, and how hard the geoms press.
        m.opt.timestep = q["step"]
        m.opt.cone, m.opt.impratio = mujoco.mjtCone.mjCONE_ELLIPTIC, 100
        m.opt.iterations, m.opt.tolerance, m.opt.solver = 200, 1e-12, mujoco.mjtSolver.mjSOL_NEWTON
        m.geom_solref[:] = [2 * q["step"], 1]
        out = []
        for act in q["acts"]:
            if "ctrl" in act:
                d.ctrl[:] = act["ctrl"]
            for body in range(1, m.nbody):
                d.xfrc_applied[body] = act.get("push", {}).get(m.body(body).name, [0] * 6)
            for _ in range(act["steps"]):
                mujoco.mj_step(m, d)
            press = {}
            for i, c in enumerate(d.contact):
                force = np.zeros(6)
                mujoco.mj_contactForce(m, d, i, force)
                pair = "-".join(sorted(m.body(m.geom_bodyid[g]).name for g in c.geom))
                press[pair] = press.get(pair, 0) + force[0]
            out.append({"at": d.xpos[1:].tolist(), "turn": d.xquat[1:].tolist(), "press": press})
        return out
    if what == "path":
        m.opt.timestep = q["step"]
        m.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_CONTACT
        if "stops" in q:
            m.jnt_solref[:] = q["stops"]
            m.jnt_solimp[:] = [0.99, 0.999, 1e-4, 0.5, 2]
            m.dof_solref[:] = q["stops"]
            m.dof_solimp[:] = [0.99, 0.999, 1e-4, 0.5, 2]
        m.opt.iterations, m.opt.tolerance = 200, 1e-14
        m.opt.solver = mujoco.mjtSolver.mjSOL_NEWTON
        if "ctrl" in q:
            d.ctrl[:] = q["ctrl"]
        out = []
        for point in range(q["points"]):
            if "commands" in q:
                d.ctrl[:] = q["commands"][point]
            for _ in range(q["every"]):
                if "acts" in q:
                    apply(m, d, q["acts"])
                mujoco.mj_step(m, d)
            out.append(d.qpos.tolist())
        return out
    raise SystemExit(f"what is {what}?")


def main():
    said = []
    for robot in json.load(sys.stdin):
        m = mujoco.MjModel.from_xml_string(robot["xml"])
        said.append([answer(m, mujoco.MjData(m), q) for q in robot["ask"]])
    json.dump(said, sys.stdout)


main()
