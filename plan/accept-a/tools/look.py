"""Reads what a trial left behind."""
import csv, json, pathlib
import numpy as np
A = pathlib.Path(__file__).resolve().parent.parent / "evidence"
J = ["pan", "lift", "elbow", "wrist", "roll", "grip"]
def truth(name):
    rows = list(csv.reader(open(A / f"{name}.truth.csv")))[1:]
    a = np.array([[float(x) for x in r] for r in rows if len(r) == 10])
    return dict(t=a[:, 0], wall=a[:, 1], q=a[:, 2:8], v=a[:, 8], status=a[:, 9])
def mover(name, tag="mover"):
    rows = [json.loads(l) for l in open(A / f"{name}.{tag}.jsonl")]
    g = [r for r in rows if "goal" in r]; p = [r for r in rows if "pos" in r and "event" not in r]; e = [r for r in rows if "event" in r]
    return dict(tg=np.array([r["sim"] for r in g]), goal=np.array([r["goal"] for r in g]).reshape(-1, 6), tp=np.array([r["sim"] for r in p]),
                pos=np.array([r["pos"] for r in p]).reshape(-1, 6), took=np.array([r.get("took", 0) for r in p]), events=e)
def cal():
    c = json.load(open(A.parent / "hf/lerobot/calibration/robots/so_follower/simulated.json"))
    return [c[k] for k in ("shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper")]
def at(tr, t): return np.array([np.interp(t, tr["t"], tr["q"][:, j]) for j in range(6)]).T
