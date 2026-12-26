"""walk.py: our duck walks in MuJoCo with the network that the Open Duck Mini project has trained, on servos without electronics.

    python walk.py                                  # the three looks, one after the other
    python walk.py --look a --seconds 60 --ahead 0.15
    python walk.py --look a --way way.csv           # and then: nihilo -C examples/duck motion --play way.csv

It shows that the body can walk before there is a board, and what the sole has to be like. Its servos obey at once: it knows nothing of their bus
and of their own controller. Needs numpy and mujoco. README.md says what the network wants to know."""
import argparse, json, os, struct
import numpy as np
import mujoco

HERE = os.path.dirname(os.path.abspath(__file__))
LEG = ("hip_yaw", "hip_roll", "hip_pitch", "knee", "ankle")
JOINTS = ["left_" + n for n in LEG] + ["neck_pitch", "head_pitch", "head_yaw", "head_roll"] + ["right_" + n for n in LEG]
# The pose round which the network was trained, rad: init_pos in experiments/v2/onnx_AWD_mujoco.py of the project, without its two antennas.
HOME = np.array([0.002, 0.053, -0.63, 1.368, -0.784, 0, 0, 0, 0, -0.003, -0.065, 0.635, 1.379, -0.796])
TICK = 0.02  # s between two answers of the network
REACH = 0.25  # rad for an answer of 1
FASTEST = 5.24  # rad/s that a goal may move


# ---- the network: an ONNX file is a protobuf, and this one holds nothing but a mean, a spread and four layers

def varint(b, i):
    v = s = 0
    while True:
        c = b[i]
        i += 1
        v |= (c & 127) << s
        s += 7
        if not c & 128:
            return v, i


def fields(b):
    i = 0
    while i < len(b):
        key, i = varint(b, i)
        if key & 7 == 0:
            v, i = varint(b, i)
        else:
            n = {1: 8, 5: 4}.get(key & 7)
            if n is None:
                n, i = varint(b, i)
            v = b[i:i + n]
            i += n
        yield key >> 3, v


class Network:
    """101 numbers in, 14 out, each between -1 and 1."""

    def __init__(self, path):
        graph = next(v for k, v in fields(open(path, "rb").read()) if k == 7)
        w = {}
        for k, v in fields(graph):
            if k == 5:
                t = list(fields(v))
                dims = [x if isinstance(x, int) else varint(x, 0)[0] for n, x in t if n == 1]
                raw = next((x for n, x in t if n == 9), None)
                if raw is not None:
                    w[next(x for n, x in t if n == 8).decode()] = np.frombuffer(raw, "<f4").reshape(dims)
        find = lambda part: next(a for n, a in w.items() if part in n)
        self.mean, self.scale = find("/sub/Read"), find("truediv_recip")
        self.layers = [(find(f"hidden_{i}_1/Cast"), find(f"hidden_{i}_1/BiasAdd")) for i in range(4)]

    def __call__(self, seen):
        x = (np.asarray(seen, np.float32) - self.mean) * self.scale
        for a, b in self.layers[:3]:
            x = x @ a + b
            x = x / (1 + np.exp(-np.clip(x, -60, 60)))
        a, b = self.layers[3]
        return np.tanh((x @ a + b)[:14]).astype(float)


# ---- the body

def body(table, look, heavier=1.0, floor=0.8, damping=0.6, armature=0.028, friction=0.052, sole=None):
    """MJCF of a look: links as masses, soles as hulls. The bodies stand as they are drawn, and `ref` makes a joint count from the 0 of the public robot."""
    joints, links, shape = table["joints"], table["looks"][look]["links"], table["looks"][look]
    on = {}
    for n in JOINTS:
        on.setdefault(joints[n]["on"], []).append(n)
    meshes = []

    def link(name, joint, at, before):
        b, p = links[name], (at - before) / 1000
        s = f'<body name="{name}" pos="{p[0]:.6f} {p[1]:.6f} {p[2] + (0 if joint else 0.17):.6f}">'
        if joint:
            j = joints[joint]
            a, r = j["axis"], np.radians(j["range_deg"])
            s += f'<joint name="{joint}" axis="{a[0]} {a[1]} {a[2]}" ref="{np.radians(j["stands_deg"]):.6f}" range="{r[0]:.4f} {r[1]:.4f}" limited="true"/>'
        else:
            s += '<freejoint/><site name="sensor" pos="0.036 0 0"/>'
        c, k = (np.array(b["centre_mm"]) - at) / 1000, np.array(b["inertia_gmm2"]) * 1e-9 * heavier
        s += f'<inertial pos="{c[0]:.6f} {c[1]:.6f} {c[2]:.6f}" mass="{b["g"] / 1000 * heavier:.6f}" '
        s += f'fullinertia="{k[0, 0]:.9f} {k[1, 1]:.9f} {k[2, 2]:.9f} {k[0, 1]:.9f} {k[0, 2]:.9f} {k[1, 2]:.9f}"/>'
        if name.endswith("_foot"):
            side = [1, 1 if name.startswith("left") else -1, 1]
            for part, points in (("", sole if sole is not None else table["tread"]), ("_web", shape["web"])):
                v = (np.array(points) * side - at) / 1000
                meshes.append(f'<mesh name="{name}{part}" vertex="{" ".join(f"{x:.6f}" for x in v.ravel())}"/>')
                s += f'<geom name="{name}{part}" type="mesh" mesh="{name}{part}" mass="0"/>'
        for n in on.get(name, []):
            s += link(joints[n]["turns"], n, np.array(joints[n]["at_mm"]), at)
        return s + "</body>"

    tree = link("trunk", None, np.zeros(3), np.zeros(3))
    return f"""<mujoco model="duck"><compiler angle="radian" autolimits="false" balanceinertia="true"/>
<option timestep="0.002" integrator="implicitfast"/>
<default><joint damping="{damping}" armature="{armature}" frictionloss="{friction}"/><geom friction="{floor} 0.02 0.001"/></default>
<asset>{"".join(meshes)}</asset>
<worldbody><geom name="floor" type="plane" size="20 20 .1"/>{tree}</worldbody>
<actuator>{"".join(f'<motor name="{n}" joint="{n}"/>' for n in JOINTS)}</actuator>
<sensor><gyro name="turns" site="sensor"/><accelerometer name="pull" site="sensor"/></sensor></mujoco>"""


# ---- what a servo takes for it

def servo(log, volts=11.1):
    """Current of the winding, A, and from the supply, A, for every step and joint: the motor and the friction of `servo/sts3215` in registry/, which BAM
    has identified on real servos. Where a joint stands, friction carries part of the load; where it moves, friction costs."""
    torque, speed, push = (np.array(x) for x in zip(*log))
    load = torque - 0.6 * speed - 0.052 * np.tanh(speed / 0.02) - 0.028 * push  # what `body` took off is not left for the leg
    ohms, kt, need = 4.1581, 2.2617, load + 0.037772 * speed + 0.023423 * push
    still, motor = np.exp(-(np.abs(speed) / 0.11593) ** 9.9855), need
    for _ in range(40):
        rub = 0.14907 + 0.1547 * np.abs(load) + 0.06767 * np.abs(motor) ** 1.5 + still * (0.14451 * np.abs(motor) + 0.25712 * np.abs(load))
        held = np.sign(need) * np.maximum(np.abs(need) - rub, 0)
        motor = (motor + np.where(np.abs(speed) < 0.11593, held, need + np.sign(speed) * rub)) / 2
    amps = motor / kt
    return amps, np.maximum((amps * ohms + kt * speed) * amps, 0) / volts + 0.03


# ---- the walk

def walk(model, network, ahead=0.1, aside=0.0, turn=0.0, seconds=8.0, beat=27, stiffness=17.11, strongest=3.23, level=True, soles=False, late=0):
    """One second of standing, then steps. `level`: 9.81 times the direction of up, and not the accelerometer; `soles`: tell it which foot stands; `late`: ticks
    that a measurement takes."""
    d, net = mujoco.MjData(model), network
    q = np.array([model.joint(n).qposadr[0] for n in JOINTS])
    v = np.array([model.joint(n).dofadr[0] for n in JOINTS])
    motor = np.array([model.actuator(n).id for n in JOINTS])
    feet, floor = [{model.geom(s + "_foot" + p).id for p in ("", "_web")} for s in ("left", "right")], model.geom("floor").id
    d.qpos[q] = HOME
    d.qpos[2] = 0.3
    mujoco.mj_forward(model, d)
    while not d.ncon:  # down until a sole touches
        d.qpos[2] -= 0.0005
        mujoco.mj_forward(model, d)
    start, answers, goal, seen, rows, log = d.qpos[:2].copy(), [np.zeros(14)] * 3, HOME.copy(), [], [], []
    square, worst, trunk, n = np.zeros(14), 0.0, model.body("trunk").id, 0
    for n in range(1, round(seconds / TICK) + 1):
        go = np.array([ahead, aside, turn, 0, 0, 0, 0]) * (n * TICK > 1.0)
        stands = [float(soles and any({c.geom1, c.geom2} & f and floor in (c.geom1, c.geom2) for c in d.contact[:d.ncon])) for f in feet]
        up = d.xmat[trunk].reshape(3, 3)[2]
        now = (d.sensor("turns").data.copy(), 9.81 * up if level else d.sensor("pull").data.copy(), d.qpos[q] - HOME, d.qvel[v] * 0.05, stands)
        seen = (seen + [now])[-(late + 1):]
        turns, pull, angles, speeds, stood = seen[0]
        phase = 2 * np.pi * n / beat
        answer = net(np.concatenate([turns, pull, go, angles, speeds, *answers, goal, stood, [np.cos(phase), np.sin(phase)]]))
        answers = [answer] + answers[:2]
        goal = np.clip(HOME + REACH * answer, goal - FASTEST * TICK, goal + FASTEST * TICK)
        for _ in range(round(TICK / model.opt.timestep)):
            d.ctrl[motor] = np.clip(stiffness * (goal - d.qpos[q]), -strongest, strongest)
            mujoco.mj_step(model, d)
            square += d.ctrl[motor] ** 2
            if n * TICK > 1:
                log.append((d.ctrl[motor].copy(), d.qvel[v].copy(), d.qacc[v].copy()))
        tilt = np.degrees(np.arccos(np.clip(d.xmat[trunk].reshape(3, 3)[2, 2], -1, 1)))
        worst = max(worst, tilt)
        rows.append([n * TICK, *d.qpos[:7], *d.qpos[q]])
        if tilt > 60:
            break
    lasting = np.sqrt(square / n / round(TICK / model.opt.timestep))
    w, x, y, z = np.array(rows)[:, 4:8].T
    turned = np.degrees(np.unwrap(np.arctan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z)))[-1])
    return dict(seconds=n * TICK, moved=d.qpos[:2] - start, turned=turned, worst=worst, fell=bool(tilt > 60), lasting=dict(zip(JOINTS, lasting)),
                rows=np.array(rows), log=log)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--look", choices="abc", action="append")
    p.add_argument("--network", default=os.path.join(HERE, "BEST_WALK_ONNX.onnx"))
    p.add_argument("--ahead", type=float, default=0.1, help="m/s that are asked for")
    p.add_argument("--aside", type=float, default=0.0, help="m/s to the left")
    p.add_argument("--turn", type=float, default=0.0, help="rad/s to the left")
    p.add_argument("--seconds", type=float, default=8.0)
    p.add_argument("--beat", type=int, default=27, help="ticks of 20 ms for two steps")
    p.add_argument("--stiffness", type=float, default=17.11, help="Nm/rad of a servo")
    p.add_argument("--strongest", type=float, default=3.23, help="Nm of a servo")
    p.add_argument("--heavier", type=float, default=1.0)
    p.add_argument("--floor", type=float, default=0.8, help="friction")
    p.add_argument("--accelerometer", action="store_true", help="feed what an accelerometer reads, and not 9.81 times the direction of up")
    p.add_argument("--soles", action="store_true", help="tell the network which foot stands, as switches in the soles would")
    p.add_argument("--late", type=int, default=0, help="ticks that a measurement takes")
    p.add_argument("--servo", action="store_true", help="say what current the servos would take")
    p.add_argument("--way", help="write the walk for `nihilo motion --play`; its joints are 0 where the duck stands")
    a = p.parse_args()
    table, network, fell = json.load(open(os.path.join(HERE, "links.json"))), Network(a.network), False
    for look in a.look or "abc":
        model = mujoco.MjModel.from_xml_string(body(table, look, heavier=a.heavier, floor=a.floor))
        r = walk(model, network, a.ahead, a.aside, a.turn, a.seconds, a.beat, a.stiffness, a.strongest, not a.accelerometer, a.soles, a.late)
        fell |= r["fell"]
        most = max(r["lasting"], key=r["lasting"].get)
        print(f"{look}: {r['seconds']:.1f} s, {r['moved'][0]:.2f} m ahead, {r['moved'][1]:.2f} m to the left, turned {r['turned']:.0f} deg, "
              f"leans {r['worst']:.1f} deg at most, {'FELL' if r['fell'] else 'stands'}; {most} works hardest, {r['lasting'][most]:.2f} Nm in the mean square")
        if a.servo and r["log"]:
            amps, supply = servo(r["log"])
            lasts, k = np.sqrt((amps ** 2).mean(0)), int(np.argmax((amps ** 2).mean(0)))
            legs = {"left leg": supply[:, :5].sum(1), "right leg": supply[:, 9:].sum(1), "neck and head": supply[:, 5:9].sum(1), "all": supply.sum(1)}
            print(f"   winding of {JOINTS[k]}: {lasts[k]:.2f} A in the mean square, {lasts[k] ** 2 * 4.1581:.1f} W of heat; from 11.1 V: "
                  + ", ".join(f"{n} {x.mean():.2f} A, at most {x.max():.2f} A" for n, x in legs.items()))
        if a.way:
            zero = np.radians([table["joints"][n]["stands_deg"] for n in JOINTS])
            with open(a.way, "w") as f:
                f.write("time,base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz," + ",".join(n + ".angle" for n in JOINTS) + "\n")
                for row in r["rows"]:
                    f.write(",".join(f"{x:.6f}" for x in [*row[:8], *(row[8:] - zero)]) + "\n")
    return 1 if fell else 0


if __name__ == "__main__":
    raise SystemExit(main())
