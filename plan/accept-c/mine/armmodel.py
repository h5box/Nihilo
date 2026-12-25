"""My own model of the arm: masses, lengths and inertias typed off examples/arm6/hw/main.nhl, nothing from `nihilo motion`.
Gear and motor friction: torque through the gear times (1 - efficiency), plus the dry friction of the motor times 15.
"""
import math
import numpy as np
import mujoco

G = 9.81
RATIO = 15.0
MOTOR_J = 56e-6  # kg m2, motor/brushless
MOTOR_DRY = 12.89e-3  # Nm
MOTOR_VISC = 23.38e-6  # Nm s/rad
ETA = 0.78


def rot(axis, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    if axis == "x":
        return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
    if axis == "y":
        return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def quat(r):
    q = np.zeros(4)
    mujoco.mju_mat2Quat(q, r.flatten())
    return q


# name, parent offset in m, rotation in the parent, axis, range in degrees, mass, centre in m, inertia xx yy zz xy xz yz
I3 = np.eye(3)
LINKS = [
    ("turret", "turn", (0, 0, .1255), I3, (0, 0, 1), 170, 1.893, (.0008, 0, .0677), (.00329, .00336, .00313, 0, -.00011, 0)),
    ("upper", "shoulder", (.0475, 0, .074), rot("x", 180) @ rot("y", 90), (0, 0, 1), 100, 1.844, (.1122, 0, -.0358),
     (.0029, .00429, .00377, 0, .000596, 0)),
    ("fore", "elbow", (.120, 0, .001), I3, (0, 0, 1), 100, .213, (.0417, 0, .0148), (7.51e-5, .00055, .000569, 0, -8.98e-5, 0)),
    ("nod", "nod", (.120, 0, .030425), I3, (0, 0, 1), 90, .074, (.0416, .0003, .0001), (1.41e-5, 2.62e-5, 2.65e-5, 4.18e-7, 2.55e-7, 0)),
    ("aside", "aside", (.0595, 0, 0), rot("x", 90), (0, 0, 1), 80, .072, (.0356, .0123, .0002),
     (2.01e-5, 2.08e-5, 2.62e-5, -9.62e-7, 2.85e-7, 0)),
    ("grip", "roll", (.0602, 0, 0), I3, (1, 0, 0), 150, .020, (.010, 0, 0), (2e-6, 2e-6, 2e-6, 0, 0, 0)),
]
# the boards behind the motors: 40 g each, points
BOARDS = {"turret": (.040, (0, 0, .074)), "upper": (.040, (.120, 0, -.060))}
JOINTS = [l[1] for l in LINKS]


def xml(timestep=1e-4, payload=0.0, ranges=True, gear_j=0.0):
    head = f"""<mujoco><compiler angle="radian" autolimits="true" balanceinertia="false"/>
<option timestep="{timestep}" gravity="0 0 -{G}" integrator="implicitfast"/><worldbody>
"""
    body = ""
    for i, (name, joint, at, r, axis, lim, m, c, inert) in enumerate(LINKS):
        q = quat(r)
        arm = RATIO ** 2 * MOTOR_J + gear_j if i < 3 else 0.02342
        lim_txt = f'range="{-math.radians(lim)} {math.radians(lim)}"' if ranges else ""
        body += f'<body name="{name}" pos="{at[0]} {at[1]} {at[2]}" quat="{q[0]} {q[1]} {q[2]} {q[3]}">'
        body += f'<joint name="{joint}" type="hinge" axis="{axis[0]} {axis[1]} {axis[2]}" armature="{arm}" {lim_txt} frictionloss="0.0001"/>'
        body += (f'<inertial pos="{c[0]} {c[1]} {c[2]}" mass="{m}" fullinertia="{inert[0]} {inert[1]} {inert[2]} '
                 f'{inert[3]} {inert[4]} {inert[5]}"/>')
        if name in BOARDS:
            bm, bp = BOARDS[name]
            body += f'<body pos="{bp[0]} {bp[1]} {bp[2]}"><inertial pos="0 0 0" mass="{bm}" diaginertia="1e-8 1e-8 1e-8"/></body>'
        if name == "grip":
            body += '<site name="disc" pos="0 0 0"/>'
            if payload:
                body += f'<body pos="0 0 0"><inertial pos="0 0 0" mass="{payload}" diaginertia="1e-7 1e-7 1e-7"/></body>'
    return head + body + "</body>" * len(LINKS) + "</worldbody></mujoco>"


def make(**k):
    return mujoco.MjModel.from_xml_string(xml(**k))


def gravity_torque(model, q):
    d = mujoco.MjData(model)
    d.qpos[:] = q
    mujoco.mj_forward(model, d)
    return d.qfrc_bias.copy()


# ---- the hub's way, by hand: limits (v, a, j), all arrive with the slowest
LIM = [(2, 8, 100)] * 3 + [(1.2, 6, 100)] * 3


def ramp(v, a, j):
    return v / a + a / j if v >= a * a / j else 2 * math.sqrt(v / j)


def duration(dist, lim):
    v, a, j = lim
    if dist == 0:
        return 0.0
    if v * ramp(v, a, j) > dist:
        lo, hi = 0, v
        for _ in range(60):
            m = (lo + hi) / 2
            if m * ramp(m, a, j) > dist:
                hi = m
            else:
                lo = m
        v = lo
        return 2 * ramp(v, a, j)
    return ramp(v, a, j) + dist / v


def cruise(dist, t, lim):
    v, a, j = lim
    lo, hi = 1e-9, v
    for _ in range(80):
        m = (lo + hi) / 2
        if m * ramp(m, a, j) > dist or ramp(m, a, j) + dist / m < t:
            hi = m
        else:
            lo = m
    return hi


def scurve(dist, lim, t_all, t):
    """position, speed, acceleration of one joint from rest to `dist` (>= 0) that takes t_all"""
    if dist == 0:
        return 0.0, 0.0, 0.0
    v = cruise(dist, t_all, lim)
    a, j = lim[1], lim[2]
    tr = ramp(v, a, j)

    def up(s):  # from 0 to v during tr
        if v >= a * a / j:
            tj, ta = a / j, tr - 2 * a / j
        else:
            tj, ta = tr / 2, 0.0
        ap = j * tj
        if s <= 0:
            return 0, 0, 0
        if s < tj:
            return j * s ** 3 / 6, j * s * s / 2, j * s
        p1, v1 = j * tj ** 3 / 6, j * tj * tj / 2
        if s < tj + ta:
            u = s - tj
            return p1 + v1 * u + ap * u * u / 2, v1 + ap * u, ap
        p2, v2 = p1 + v1 * ta + ap * ta * ta / 2, v1 + ap * ta
        u = min(s, tr) - tj - ta
        return p2 + v2 * u + ap * u * u / 2 - j * u ** 3 / 6, v2 + ap * u - j * u * u / 2, ap - j * u

    if t <= 0:
        return 0.0, 0.0, 0.0
    if t < tr:
        return up(t)
    d_r = v * tr / 2
    if t < t_all - tr:
        return d_r + v * (t - tr), v, 0.0
    if t < t_all:
        p, w, b = up(t_all - t)
        return dist - p, w, -b
    return dist, 0.0, 0.0


def way(goal_deg, start_deg=(0,) * 6):
    d = [math.radians(g - s) for g, s in zip(goal_deg, start_deg)]
    t_all = max(duration(abs(x), l) for x, l in zip(d, LIM))

    def at(t):
        out = []
        for x, l, s in zip(d, LIM, start_deg):
            p, v, a = scurve(abs(x), l, t_all, t)
            k = 1 if x >= 0 else -1
            out.append((math.radians(s) + k * p, k * v, k * a))
        return out

    return at, t_all


if __name__ == "__main__":
    m = make()
    np.set_printoptions(precision=4, suppress=True)
    print("moving mass", sum(l[6] for l in LINKS) + .08, "with base", sum(l[6] for l in LINKS) + .08 + 1.76 + .04)
    q = np.zeros(6)
    q[1] = math.pi / 2
    print("stretched out level, to hold (Nm):", gravity_torque(m, q))
    # hardest pose of each joint
    best = np.zeros(6)
    rng = np.random.default_rng(1)
    for _ in range(40000):
        q = rng.uniform(-1, 1, 6) * np.radians([170, 100, 100, 90, 80, 150])
        best = np.maximum(best, abs(gravity_torque(m, q)))
    print("hardest over 40000 poses:", best)
    d = mujoco.MjData(m)
    d.qpos[1] = math.pi / 2
    mujoco.mj_forward(m, d)
    M = np.zeros((6, 6))
    mujoco.mj_fullM(m, M, d.qM) if hasattr(d, "qM") else None
    print("inertia about each axis, stretched, with rotors:", np.diag(M))
    sh = d.xanchor[1]
    print("shoulder to disc (m):", np.linalg.norm(d.site("disc").xpos - sh), "disc at", d.site("disc").xpos)
    at, t_all = way((20, 25, -30, 20, 15, 30))
    print("way takes", t_all, "cruise", [cruise(abs(math.radians(x)), t_all, l) for x, l in zip((20, 25, 30, 20, 15, 30), LIM)])
    print("at 0.28 s", [round(math.degrees(a[0]), 2) for a in at(.28)], [round(a[1], 3) for a in at(.28)])
