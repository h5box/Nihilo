"""walk.py: our duck walks in MuJoCo with the network that the Open Duck Mini project has trained.

    python walk.py                                  # the three looks, one after the other, on joints that obey at once
    python walk.py --real                           # on the servos that we have chosen, with their motor, friction and controller
    python walk.py --look a --way way.csv           # and then: nihilo -C examples/duck motion --play way.csv

It shows that the body can walk before there is a board, and what the sole has to be like. What the computer of the duck does is in program.py; the numbers
of the servos come from registry/servo/sts3215. Needs numpy and mujoco. README.md says what came of it."""
import argparse, json, os, re
import numpy as np
import mujoco
from program import BEAT, HOME, JOINTS, STEP, TICK, Joints, Network, Walker

HERE = os.path.dirname(os.path.abspath(__file__))
PACKAGE = os.path.join(HERE, "../../../registry/servo/sts3215/package.nhl")


# ---- the body

def body(table, look, heavier=1.0, floor=0.8, damping=0.6, armature=0.028, friction=0.052, sole=None):
    """MJCF of a look: links as masses, soles as hulls. The bodies stand as they are drawn, and `ref` makes a joint count from the 0 of the public robot.
    Damping, armature and friction are those of the joints on which the network was trained."""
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


# ---- the joints

def numbers(part):
    """What the package of a servo says about its motor."""
    text = open(PACKAGE).read()
    text = text[text.index(f"part {part} {{"):]
    return {n: float(v) for n, v in re.findall(r"^    param (\w+) (?:number|resistance) ([-+.\de]+)", text[:text.index("\n}\n")], re.M)}


class Obedient:
    """The joints of the training: a stiffness and a strongest torque, and they obey at once."""
    step, at_once = 0.002, True

    def __init__(self, stiffness=17.11, strongest=3.23):
        self.stiffness, self.strongest = stiffness, strongest

    def body(self, table, look, **more):
        return body(table, look, **more)

    def hear(self, goal, angles, speeds):
        self.goal = goal

    def push(self, model, d, q, v):
        return np.clip(self.stiffness * (self.goal - d.qpos[q]), -self.strongest, self.strongest)


class Servos:
    """`servo/sts3215` of registry/: the motor and the friction that BAM has identified on real ones, and its own controller, which turns the way that is
    left to its goal into volts. Its encoder has 4096 steps, and what it has measured is 10 ms old when the new goals come."""
    step, at_once = 0.001, False

    def __init__(self, part="Sts3215C018", volts=11.1, joints=None, gain=32, rubs=1.0):
        """`joints`: `Joints` of program.py; without it the goals are sent as they are, with this `gain`. `rubs`: times the friction of the package."""
        self.of, self.volts, self.joints, self.gain, self.rubs = numbers(part), volts, joints, joints.GAIN if joints else gain, rubs
        self.brake = self.of["kt"] ** 2 / self.of["ohms"]
        self.inner, self.amps, self.supply = HOME.copy(), [], []

    def body(self, table, look, **more):
        return body(table, look, damping=self.brake + self.of["viscous"], armature=self.of["inertia"], friction=0.1, **more)

    def hear(self, goal, angles, speeds):
        self.goal = np.round((self.joints.goals(goal, angles, speeds) if self.joints else goal) / STEP) * STEP

    def push(self, model, d, q, v):
        s, speed = self.of, d.qvel[v]
        # Its inner goal runs to the goal, no faster than it can; no ramp is set.
        self.inner = self.inner + np.clip(self.goal - self.inner, -s["speed"] * self.step, s["speed"] * self.step)
        off = np.floor(self.inner / STEP + 0.5) - np.floor(d.qpos[q] / STEP + 0.5)
        duty = np.clip(off * STEP * self.gain * s["gain"], -0.97, 0.97)
        amps = (duty * self.volts - s["kt"] * speed) / s["ohms"]
        # Dry friction hangs on what presses on the gears from both sides: the motor, and what the leg does, without the friction itself.
        rows = d.efc_type[:d.nefc] == mujoco.mjtConstraint.mjCNSTR_FRICTION_DOF
        dry = np.zeros(model.nv)
        dry[d.efc_id[:d.nefc][rows]] = d.efc_force[:d.nefc][rows]
        motor, load = s["kt"] * amps, (d.qfrc_constraint - dry - d.qfrc_bias)[v]
        still = s["still"] + np.abs(load * s["still_by_load"] - motor * s["still_by_motor"])
        less = np.where(np.abs(load) < np.abs(motor), s["still_by_load2"] * load**2, s["still_by_motor2"] * motor**2)
        still += np.where(motor * load < 0, less, 0)
        rub = s["friction"] + np.abs(load * s["by_load"] - motor * s["by_motor"]) + s["gear"] * np.abs(motor) ** 1.5
        model.dof_frictionloss[v] = self.rubs * (rub + still * np.exp(-(np.abs(speed) / s["slow"]) ** s["steep"]))
        self.amps.append(amps)
        self.supply.append(np.maximum(duty * amps, 0) + 0.03)
        return s["kt"] * duty * self.volts / s["ohms"]  # what the motor brakes by itself is in the damping of the body


# ---- the walk

def walk(model, network, joints, ahead=0.1, aside=0.0, turn=0.0, seconds=8.0, beat=BEAT, straight=0.0, level=True, soles=False, late=0, shove=None):
    """One second of standing, then steps. `level`: 9.81 times the direction of up, and not the accelerometer; `soles`: tell it which foot stands; `late`: ticks
    that a measurement takes; `shove`: (s, Ns ahead, Ns to the left), in a tenth of a second."""
    d, walker = mujoco.MjData(model), Walker(network, beat, straight)
    model.opt.timestep = joints.step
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
    start, seen, rows, square, worst, trunk, n = d.qpos[:2].copy(), [], [], np.zeros(14), 0.0, model.body("trunk").id, 0

    def look():
        stands = [float(soles and any({c.geom1, c.geom2} & f and floor in (c.geom1, c.geom2) for c in d.contact[:d.ncon])) for f in feet]
        up = d.xmat[trunk].reshape(3, 3)[2].copy()
        steps = 1 if joints.at_once else STEP
        angles, speeds = (np.round(x / steps) * steps if steps < 1 else x.copy() for x in (d.qpos[q], d.qvel[v]))
        return dict(turns=d.sensor("turns").data.copy(), pull=9.81 * up if level else d.sensor("pull").data.copy(), angles=angles, speeds=speeds, up=up, stands=stands)

    now, steps = look(), round(TICK / joints.step)
    for n in range(1, round(seconds / TICK) + 1):
        now = look() if joints.at_once else now
        seen = (seen + [now])[-(late + 1):]
        wish = (ahead, aside, turn) if n * TICK > 1.0 else (0.0, 0.0, 0.0)
        joints.hear(walker.step(**seen[0], ahead=wish[0], aside=wish[1], turn=wish[2]), seen[0]["angles"], seen[0]["speeds"])
        d.xfrc_applied[trunk, :2] = np.array(shove[1:]) / 0.1 if shove and shove[0] <= n * TICK < shove[0] + 0.1 - 1e-9 else 0
        for k in range(steps):
            if k == steps // 2:
                now = look()
            d.ctrl[motor] = joints.push(model, d, q, v)
            mujoco.mj_step(model, d)
            square += d.ctrl[motor] ** 2
        tilt = np.degrees(np.arccos(np.clip(d.xmat[trunk].reshape(3, 3)[2, 2], -1, 1)))
        worst = max(worst, tilt)
        rows.append([n * TICK, *d.qpos[:7], *d.qpos[q]])
        if tilt > 60:
            break
    lasting = np.sqrt(square / n / steps)
    w, x, y, z = np.array(rows)[:, 4:8].T
    turned = np.degrees(np.unwrap(np.arctan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z)))[-1])
    return dict(seconds=n * TICK, moved=d.qpos[:2] - start, turned=turned, worst=worst, fell=bool(tilt > 60), lasting=dict(zip(JOINTS, lasting)), rows=np.array(rows))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--look", choices="abc", action="append")
    p.add_argument("--network", default=os.path.join(HERE, "BEST_WALK_ONNX.onnx"))
    p.add_argument("--links", default=os.path.join(HERE, "links.json"))
    p.add_argument("--ahead", type=float, default=0.1, help="m/s that are asked for")
    p.add_argument("--aside", type=float, default=0.0, help="m/s to the left")
    p.add_argument("--turn", type=float, default=0.0, help="rad/s to the left")
    p.add_argument("--straight", type=float, help="rad/s of turn for each rad that it has turned away unasked; 2 with --real, else 0")
    p.add_argument("--seconds", type=float, default=8.0)
    p.add_argument("--beat", type=int, default=BEAT, help="ticks of 20 ms for two steps")
    p.add_argument("--heavier", type=float, default=1.0)
    p.add_argument("--floor", type=float, default=0.8, help="friction")
    p.add_argument("--accelerometer", action="store_true", help="feed what an accelerometer reads, and not 9.81 times the direction of up")
    p.add_argument("--soles", action="store_true", help="tell the network which foot stands, as switches in the soles would")
    p.add_argument("--late", type=int, default=0, help="ticks that a measurement takes")
    p.add_argument("--shove", type=float, nargs=3, metavar=("S", "AHEAD", "LEFT"), help="when, and how many Ns ahead and to the left")
    p.add_argument("--stiffness", type=float, default=17.11, help="Nm/rad of a joint that obeys at once")
    p.add_argument("--strongest", type=float, default=3.23, help="Nm of such a joint")
    p.add_argument("--real", action="store_true", help="the servos of registry/, and the goals that `Joints` of program.py makes for them")
    p.add_argument("--plain", type=int, metavar="GAIN", help="the servos of registry/, and the goals as they are; GAIN: their register 21")
    p.add_argument("--small", action="store_true", help="the servo for 7.4 V, on which the network was trained")
    p.add_argument("--volts", type=float, help="of the servos; 11.1, small ones 7.4")
    p.add_argument("--reckons", type=float, metavar="VOLTS", help="with --real, what the program takes the supply for; it is told the truth if omitted")
    p.add_argument("--rubs", type=float, default=1.0, help="times the friction of the package")
    p.add_argument("--way", help="write the walk for `nihilo motion --play`; its joints are 0 where the duck stands")
    a = p.parse_args()
    if a.real and (a.small or a.plain is not None):
        p.error("--real is for the servo for 12 V and has a gain of its own")
    table, network, fell = json.load(open(a.links)), Network(a.network), False
    for look in a.look or "abc":
        volts = a.volts or (7.4 if a.small else 11.1)
        if a.real:
            joints = Servos(volts=volts, joints=Joints(a.reckons or volts), rubs=a.rubs)
        elif a.plain is not None or a.small:
            joints = Servos("Sts3215C001" if a.small else "Sts3215C018", volts, None, 32 if a.plain is None else a.plain, a.rubs)
        else:
            joints = Obedient(a.stiffness, a.strongest)
        model = mujoco.MjModel.from_xml_string(joints.body(table, look, heavier=a.heavier, floor=a.floor))
        straight = a.straight if a.straight is not None else 2.0 if a.real else 0.0
        r = walk(model, network, joints, a.ahead, a.aside, a.turn, a.seconds, a.beat, straight, not a.accelerometer, a.soles, a.late, a.shove)
        fell |= r["fell"]
        most = max(r["lasting"], key=r["lasting"].get)
        says = f"; {most} works hardest, {r['lasting'][most]:.2f} Nm in the mean square"
        if not joints.at_once:
            amps, supply = np.array(joints.amps), np.array(joints.supply)
            lasts, k = np.sqrt((amps ** 2).mean(0)), int(np.argmax((amps ** 2).mean(0)))
            legs = {"left leg": supply[:, :5].sum(1), "right leg": supply[:, 9:].sum(1), "neck and head": supply[:, 5:9].sum(1), "all": supply.sum(1)}
            says = f"\n   winding of {JOINTS[k]}: {lasts[k]:.2f} A in the mean square, {lasts[k] ** 2 * joints.of['ohms']:.1f} W of heat; from {volts:g} V: "
            says += ", ".join(f"{n} {x.mean():.2f} A, at most {x.max():.2f} A" for n, x in legs.items())
        print(f"{look}: {r['seconds']:.1f} s, {r['moved'][0]:.2f} m ahead, {r['moved'][1]:.2f} m to the left, turned {r['turned']:.0f} deg, "
              f"leans {r['worst']:.1f} deg at most, {'FELL' if r['fell'] else 'stands'}{says}")
        if a.way:
            zero = np.radians([table["joints"][n]["stands_deg"] for n in JOINTS])
            with open(a.way, "w") as f:
                f.write("time,base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz," + ",".join(n + ".angle" for n in JOINTS) + "\n")
                for row in r["rows"]:
                    f.write(",".join(f"{x:.6f}" for x in [*row[:8], *(row[8:] - zero)]) + "\n")
    return 1 if fell else 0


if __name__ == "__main__":
    raise SystemExit(main())
