#!/usr/bin/env python3
"""The duck on a board that is simulated by Nihilo: program.py with the network on one side, the body of walk.py in MuJoCo on the other.

    on_board.py lines                                    the servos of a project, with the pose at the start
    on_board.py run PROJECT [--look a] [--ahead 0.1] [--turn 0] [--port pc] [--set NAME=VALUE ..] [--at S:NAME=VALUE ..]
                            [--ready 2] [--seconds 8] [--in-the-air] [--held FROM:TO:JOINTS ..] [--feel SENSOR[:x,y,z]]
                            [--told told.py] [--volts NET ..] [--hear TERMINAL] [--record walk.jsonl] [--nihilo PROGRAM]

`--port`: the terminal in the harness that stands for the serial port of the computer, 1 Mbit/s. `--set`: stimuli before
anything else, such as the plug of the battery. `--at`: stimuli `S` seconds after the beginning; the program starts at `--ready`
seconds, and is put on the floor 6 s after it; `--ahead` m/s and `--turn` rad/s are asked for a second later. Until then, and with
`--in-the-air` for ever, somebody holds the duck by its body.

`--held`: from one second to another these joints cannot move, whatever their servos do: names of joints or `left`, `right`,
`neck`, with commas. `--feel imu` moves the knobs accel_x .. gyro_z of the part `imu` in the harness or on the board as the body
moves; `--feel imu:-y,-z,x` if its x axis looks to the right of the duck, its y axis down and its z axis ahead (the axes of the body:
x ahead, y to the left, z up).
`--told told.py`: the program learns how the body stands and turns from what `--hear` hears of the board. The file holds a class `Told` with
`hears(bytes)` and the attributes `turns` (rad/s) and `up` (of length 1), both in the axes of the body. Without it the program knows the truth.
`--record`: a line of JSON for each millisecond with what is true (roll and pitch in degrees, turning in degrees a second, force in g as
a sensor of acceleration feels it, both along the axes of the body, feet, angles and torques of the joints, volts) and what `--hear` has heard, in hexadecimal.

Needs numpy and mujoco. A second of walking takes ten and more.
"""
import argparse, importlib.util, json, math, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[2] / "python")]
from program import HOME, JOINTS, NAMES, Network, Program, SERVOS  # noqa: E402
from walk import body  # noqa: E402

START = [float(HOME[JOINTS.index(n)]) for n in NAMES]
LEGS = {"left": NAMES[:5], "right": NAMES[5:10], "neck": NAMES[10:]}
ROTOR = 0.023423  # kg m2 at the output of an STS3215; its friction and its motor are in the simulated servo
STANDS = 1.5  # N on a sole that close its switch
FEELS = ["accel_x", "accel_y", "accel_z", "gyro_x", "gyro_y", "gyro_z"]


def lines():
    start = [round(math.degrees(a), 4) + 0.0 for a in START]
    print("// in the device, each with `{ owned }` (a servo is a real part and may not stand in `harness`)")
    for i, a in enumerate(start, 1):
        print(f"s{i}: Sts3215C018(id: {i}, angle: {a:.4f})  // {NAMES[i - 1]}: VCC, GND, SIGNAL to its cable")
    print("limbs: Limbs(joints: 14, " + ", ".join(f"a{i}: {a:.4f}" for i, a in enumerate(start, 1)) + ")")
    print("; ".join(f"s{i}.out -- limbs.s{i}" for i in SERVOS))


def pair(text):
    name, value = text.split("=")
    return name, float(value)


def run(a):
    import mujoco
    import numpy as np
    from nihilo_gym import Simulation
    from nihilo_gym.limbs import Limbs

    simulation = Simulation(a.project, a.nihilo)
    shape = body(json.load(open(HERE / "links.json")), a.look, damping=0, armature=ROTOR, friction=0).replace('timestep="0.002"', 'timestep="0.001"')
    limbs = Limbs(simulation, mujoco.MjModel.from_xml_string(shape), NAMES)
    data, heard, waiting = limbs.data, bytearray(), bytearray()
    low, high, log, record = {}, {}, [], []
    later = sorted((float(s.split(":", 1)[0]), *pair(s.split(":", 1)[1])) for s in a.at)
    now = 0
    model = limbs.model
    sensor, _, axes = (a.feel or "").partition(":")
    turned = np.array([[(-1 if n[0] == "-" else 1) * (n[-1] == c) for c in "xyz"] for n in (axes or "x,y,z").split(",")], float)
    assert turned.shape == (3, 3) and np.linalg.det(turned) == 1, "--feel: three axes, right-handed, such as -y,x,z"
    soles = [{model.geom(side + "_foot" + part).id for part in ("", "_web")} for side in ("left", "right")]
    held = []
    for one in a.held:
        since, until, which = one.split(":")
        names = [n for j in which.split(",") for n in LEGS.get(j, [j])]
        held.append((float(since) * 1000, float(until) * 1000, [model.jnt_dofadr[model.joint(n).id] for n in names]))

    def feet_on_the_floor():
        force, on = np.zeros(6), [0.0, 0.0]
        for i in range(data.ncon):
            for k, sole in enumerate(soles):
                if sole & set(data.contact[i].geom.tolist()):
                    mujoco.mj_contactForce(model, data, i, force)
                    on[k] += force[0]
        return [int(f > STANDS) for f in on]

    def up_in_the_body():
        turn = np.zeros(9)
        mujoco.mju_quat2Mat(turn, data.qpos[3:7])
        return turn.reshape(3, 3)[2]

    def tilt_now():
        w, x, y, z = data.qpos[3:7]
        roll = math.degrees(math.atan2(2 * (w * x + y * z), 1 - 2 * (x * x + y * y)))
        return roll, math.degrees(math.asin(max(-1, min(1, 2 * (w * y - z * x)))))

    told = None
    if a.told:
        spec = importlib.util.spec_from_file_location("told", a.told)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        told = module.Told()

    def feel():
        if told:
            return np.array(told.turns, float), np.array(told.up, float)
        return (np.zeros(3) if limbs.fixed else data.sensor("turns").data.copy()), up_in_the_body()

    class Port:
        write = staticmethod(waiting.extend)

        @staticmethod
        def read():
            said = bytes(heard)
            heard.clear()
            return said

    def go(ms):
        nonlocal now
        for _ in range(ms):
            sets = {}
            while later and later[0][0] * 1000 <= now:
                _, name, value = later.pop(0)
                sets[name] = value
            model.dof_frictionloss[:] = 0
            for since, until, dofs in held:
                if since <= now < until:
                    model.dof_frictionloss[dofs] = 100  # Nm: more than any servo has
            standing = feet_on_the_floor()
            # A body that is held does not fall, which MuJoCo does not know.
            force, turning = (up_in_the_body(), np.zeros(3)) if limbs.fixed else (data.sensor("pull").data / 9.81, data.sensor("turns").data.copy())
            feels = [*(turned @ force), *np.degrees(turned @ turning)]
            if sensor and now:
                sets.update((f"{sensor}.{k}", round(float(v), 6)) for k, v in zip(FEELS, feels))
            send = {a.port: bytes(waiting)} if waiting else None
            waiting.clear()
            answer = limbs.step(1, send=send, set=sets or None, volts=a.volts)
            heard.extend(answer["heard"].get(a.port, b""))
            if told:
                told.hears(answer["heard"].get(a.hear, b""))
            log.extend(answer["log"])
            for net, v in answer.get("volts", {}).items():
                low[net], high[net] = min(v, low.get(net, v)), max(v, high.get(net, v))
            if a.record:
                roll, pitch = tilt_now()
                record.append({
                    "ms": now, "roll": round(roll, 3), "pitch": round(pitch, 3), "turning": np.degrees(turning).round(2).tolist(),
                    "force": force.round(4).tolist(),
                    "feet": standing, "angles": [round(float(data.joint(n).qpos[0]), 5) for n in NAMES], "torques": limbs.torque.round(4).tolist(),
                    "volts": answer.get("volts", {}), "heard": answer["heard"].get(a.hear, b"").hex(),
                })  # fmt: skip
            now += 1

    began = time.time()
    limbs.step(1, set=dict(pair(s) for s in a.set) or None)
    go(round(a.ready * 1000))
    program = Program(Port, feel, Network(HERE / "BEST_WALK_ONNX.onnx"))
    sleeps = program.run()
    while now < (a.ready + 6) * 1000:  # it says hello, and stands in the air in its first pose
        go(next(sleeps))
    silent, before = list(program.silent), program.missing
    program.asked = program.missing = 0
    if not a.in_the_air:
        data.qpos[2] = 0.3
        mujoco.mj_forward(model, data)
        while not data.ncon:  # down until a sole touches
            data.qpos[2] -= 0.0005
            mujoco.mj_forward(model, data)
        limbs.fixed = False
        program.wish = (0.0, 0.0, 0.0)
    feet = data.qpos[2]
    start, fell, tilt, began_at, round_by, looked = now, None, 0.0, data.qpos[:2].copy(), 0.0, 0.0
    while now - start < a.seconds * 1000:
        go(next(sleeps))
        t = (now - start) / 1000
        if program.wish and t >= 1:
            program.wish = (a.ahead, 0.0, a.turn)
        w, x, y, z = data.qpos[3:7]
        tilt = max(tilt, math.degrees(math.acos(max(-1, min(1, 1 - 2 * (x * x + y * y))))))
        heading = math.degrees(math.atan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z)))
        round_by, looked = round_by + (heading - looked + 180) % 360 - 180, heading
        if fell is None and data.qpos[2] < 0.6 * feet:
            fell = t
    behind = np.degrees(np.abs([program.angles[JOINTS.index(n)] - data.joint(n).qpos[0] for n in NAMES])).max()
    if a.record:
        Path(a.record).write_text("".join(json.dumps(r) + "\n" for r in record))
    print(json.dumps({
        "metres_ahead": round(float(data.qpos[0] - began_at[0]), 3), "metres_to_the_left": round(float(data.qpos[1] - began_at[1]), 3),
        "turned_deg": round(round_by, 1), "fell_after_s": fell, "most_tilt_deg": round(tilt, 1),
        "servos_that_did_not_say_hello": silent, "answers_missing_before": before,
        "answers_missing": program.missing, "answers_asked": program.asked, "worst_answer_off_by_deg": round(float(behind), 2),
        "volts": {n: [round(low[n], 3), round(high[n], 3)] for n in low}, "log": log[-12:], "took_s": round(time.time() - began),
    }))  # fmt: skip


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="what", required=True)
    sub.add_parser("lines")
    r = sub.add_parser("run")
    r.add_argument("project")
    r.add_argument("--look", choices=["a", "b", "c"], default="a")
    r.add_argument("--ahead", type=float, default=0.1)
    r.add_argument("--turn", type=float, default=0)
    r.add_argument("--port", default="pc")
    r.add_argument("--set", nargs="*", action="extend", default=[])
    r.add_argument("--at", nargs="*", action="extend", default=[])
    r.add_argument("--ready", type=float, default=2)
    r.add_argument("--seconds", type=float, default=8)
    r.add_argument("--in-the-air", action="store_true")
    r.add_argument("--volts", nargs="*", action="extend", default=[])
    r.add_argument("--held", nargs="*", action="extend", default=[])
    r.add_argument("--feel")
    r.add_argument("--hear")
    r.add_argument("--told")
    r.add_argument("--record")
    r.add_argument("--nihilo", default="nihilo")
    a = p.parse_args()
    lines() if a.what == "lines" else run(a)
