"""When two links that no joint connects first stand in each other, as MuJoCo sees it: model.xml motion.csv."""
import csv
import json
import sys

try:
    import mujoco
except ImportError:
    print("missing")
    sys.exit()

model = mujoco.MjModel.from_xml_path(sys.argv[1])
data = mujoco.MjData(model)
name = lambda body: mujoco.mj_id2name(model, mujoco.mjtObj.mjOBJ_BODY, body)
first = {}
with open(sys.argv[2]) as f:
    for row in csv.DictReader(f):
        for j in range(model.njnt):
            data.qpos[model.jnt_qposadr[j]] = float(row[mujoco.mj_id2name(model, mujoco.mjtObj.mjOBJ_JOINT, j) + ".angle"])
        mujoco.mj_forward(model, data)
        for c in data.contact[: data.ncon]:
            a, b = sorted(model.geom_bodyid[[c.geom1, c.geom2]])
            if c.dist > -1e-4 or model.body_parentid[b] == a:
                continue
            first.setdefault(f"{name(a)} {name(b)}", [float(row["time"]), 0.0])
            first[f"{name(a)} {name(b)}"][1] = max(first[f"{name(a)} {name(b)}"][1], -1e3 * c.dist)
print(json.dumps(first))
