#!/usr/bin/env python3
"""How exact do the middles of the joints have to be? The duck of ../walk/walk.py --real, look c, 11.1 V, whose joints stand elsewhere than their servos say.
README.md has what came out.

    python errors.py signs [SEEDS]     every joint is wrong by 1, 2, 4 or 7 degrees, to a side that chance picks
    python errors.py discs [SEEDS]     what is left when the discs go on in this way or that, without and with `servos.py trim`

Each duck only stands for 4 s, and in other tries walks ahead at 0.1 m/s and turns at 0.6 rad/s to either side for 8 s. While it walks the program knows the true way
up; only `trim` sees it through the sensor's errors. Two processes, about 1.5 s of one processor for each try. Needs numpy and mujoco."""
import json, math, os, sys
from multiprocessing import Pool
from pathlib import Path

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
WALK = Path(__file__).resolve().parent / "../walk"
sys.path.insert(0, str(WALK))
import mujoco  # noqa: E402
import numpy as np  # noqa: E402

import walk  # noqa: E402
from program import HOME, JOINTS, Joints, Network  # noqa: E402

VOLTS = 11.1
PLAY = 1.1 + 0.25  # degrees to either side: M3 in holes of 3.2 mm, 7 mm from the axis; half of the 0.5 degrees that the servo's document allows its gears
SENSOR = 0.7, 0.5  # degrees, one sigma: its zero (12 mg), and how the board sits in the trunk, an estimate
FOOT = 0.4, 0.5  # degrees, one sigma, estimates: how flat somebody holds a sole, how level the table is
# How the toothed disc goes on: 25 teeth are 14.4 degrees apart; the best of four quarter turns leaves an eighth of that; a person's eye and a ruler are estimates,
# one sigma.
DISCS = {
    "any tooth": lambda r: r.uniform(-7.2, 7.2, 14),
    "best quarter turn": lambda r: r.uniform(-1.8, 1.8, 14),
    "by eye": lambda r: r.normal(0, 2, 14),
    "with a ruler": lambda r: r.normal(0, 0.7, 14),
}
LEGS = [[(JOINTS.index(f"{side}_{n}"), -1 if (side, n) == ("right", "hip_pitch") else 1) for n in ("hip_pitch", "knee", "ankle")] for side in ("left", "right")]


def model(wrong):
    """`wrong`: degrees by which each joint stands further than its servo says. MuJoCo turns a joint by what it reads less `qpos0`; where it stops belongs to where
    it stands."""
    made = mujoco.MjModel.from_xml_string(walk.Servos(volts=VOLTS, joints=Joints()).body(json.loads((WALK / "links.json").read_text()), "c"))
    made.qpos0[[made.joint(n).qposadr[0] for n in JOINTS]] -= np.radians(wrong)
    made.jnt_range[[made.joint(n).id for n in JOINTS]] -= np.radians(wrong)[:, None]
    return made


def trim(wrong, sensor, r):
    """What `servos.py trim` does: each leg in turn stands on a level book, and what is wrong with its three pitch joints together goes, a third from each."""
    level = r.normal(0, FOOT[1])
    for leg in LEGS:
        found = sum(way * wrong[j] for j, way in leg) + sensor + level + r.normal(0, FOOT[0])
        for j, way in leg:
            wrong[j] -= way * found / 3


def stands(wrong, seconds=4.0):
    """Degrees by which it leans in the end when its joints only hold the pose in which it begins."""
    made, motor = model(wrong), walk.Servos(volts=VOLTS, joints=Joints())
    made.opt.timestep = motor.step
    d = mujoco.MjData(made)
    q, v = (np.array([getattr(made.joint(n), k)[0] for n in JOINTS]) for k in ("qposadr", "dofadr"))
    d.qpos[q], d.qpos[2] = HOME, 0.3
    mujoco.mj_forward(made, d)
    while not d.ncon:
        d.qpos[2] -= 0.0005
        mujoco.mj_forward(made, d)
    motor.goal = HOME.copy()
    for _ in range(round(seconds / motor.step)):
        d.ctrl[:] = motor.push(made, d, q, v)
        mujoco.mj_step(made, d)
    return math.degrees(math.acos(min(1.0, d.body("trunk").xmat[8])))


def one(job):
    kind, trimmed, seed, ahead, turn = job
    r = np.random.default_rng(seed)
    if isinstance(kind, int):
        wrong = kind * r.choice([-1.0, 1.0], 14)
    else:
        wrong = DISCS[kind](r) + r.uniform(-PLAY, PLAY, 14)
        if trimmed:
            trim(wrong, r.normal(0, math.hypot(*SENSOR)), r)
    leans = stands(wrong) if ahead else 0.0
    walked = walk.walk(model(wrong), Network(WALK / "BEST_WALK_ONNX.onnx"), walk.Servos(volts=VOLTS, joints=Joints()), ahead, 0.0, turn, 8.0, straight=2.0)
    return leans, walked["fell"], walked["moved"][0], abs(walked["turned"])


def table(kinds, seeds):
    ways = ((0.1, 0.0), (0.0, 0.6), (0.0, -0.6))
    jobs = [(*k, s, *w) for k in kinds for s in range(seeds) for w in ways]
    with Pool(2) as pool:
        done = dict(zip(jobs, pool.map(one, jobs, chunksize=3)))
    print(f"{'':42}topples     falls when it   falls when   ahead, m, in the   degrees turned,")
    print(f"{'':42}standing    walks ahead     it turns     middle of all      in the middle")
    for k in kinds:
        ahead, turns = [done[(*k, s, *ways[0])] for s in range(seeds)], [done[(*k, s, *w)] for s in range(seeds) for w in ways[1:]]
        name = f"{k[0]} degrees" if isinstance(k[0], int) else k[0] + (", then trim" if k[1] else "")
        print(f"{name:42}{sum(x[0] > 30 for x in ahead):3} of {seeds:<3}   {sum(x[1] for x in ahead):3} of {seeds:<3}      {sum(x[1] for x in turns):3} of {2 * seeds:<3}"
              f"   {np.median([x[2] for x in ahead]):6.2f}             {np.median([x[3] for x in turns]):4.0f}")  # fmt: skip


if __name__ == "__main__":
    what, seeds = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 24
    table([(size, False) for size in (0, 1, 2, 4, 7)] if what == "signs" else [(kind, trimmed) for kind in DISCS for trimmed in (False, True)], seeds)
