"""Compares the servo with BAM (https://github.com/Rhoban/bam, Apache-2.0), whose parameters were
measured on real ones: the same pendulum, the same goals, both simulated.

    bam_referee.py <program made of track.c> <numbers of the package, JSON>
"""
import json
import subprocess
import sys

import numpy as np
from bam.actuators import actuators
from bam.model import load_model
from bam.simulate import Simulator
from bam.testbench import Pendulum

DT = 1e-3
FIT = {"12V": ("feetech_sts3215_12V", "m1"), "7.4V": ("feetech_sts3215_7_4V", "m5")}


def is_the_fit(volts, row):
    """What stands in the package is what BAM has published."""
    p = load_model(motor_name=FIT[volts][0], model=FIT[volts][1])
    found = {
        "kt": p.actuator.model.kt.value,
        "ohms": p.R.value,
        "inertia": p.armature.value,
        "friction": p.friction_base.value,
        "viscous": p.friction_viscous.value,
        "gain": p.error_gain_ratio.value * p.actuator.error_gain,
        "speed": p.max_velocity.value,
    }
    for name, value in found.items():
        assert abs(row[name] - value) < 1e-3 * value, (volts, name, row[name], value)


def goals(random, n):
    """Steps, ramps and waves, one after the other."""
    t = np.arange(n) * DT
    kind = random.integers(3)
    if kind == 0:
        return np.repeat(random.uniform(-1.5, 1.5, n // 500 + 1), 500)[:n]
    if kind == 1:
        points = np.arange(0, n + 700, 700) * DT
        return np.interp(t, points, random.uniform(-1.5, 1.5, len(points)))
    return random.uniform(0.2, 1.2) * np.sin(2 * np.pi * random.uniform(0.2, 2) * t)


def compare(program, volts, random, acceleration):
    log = {"mass": random.uniform(0.05, 0.6), "arm_mass": 0.05, "length": random.uniform(0.1, 0.2)}
    start = random.uniform(-0.5, 0.5)
    model = load_model(motor_name=FIT[volts][0], model="m1")
    model.actuator.testbench = Pendulum(log)
    model.actuator.vin = supply = float(volts[:-1])
    model.actuator.profile_acceleration = model.actuator.register_acceleration(0, acceleration, 1)
    model.q_offset.value = 0.0
    kt, gain = model.kt.value, model.error_gain_ratio.value * model.actuator.error_gain
    first = [kt, model.R.value, model.armature.value, model.friction_base.value, model.friction_viscous.value, gain]
    first += [model.max_velocity.value, supply, log["mass"], log["arm_mass"], log["length"], start]
    wanted = goals(random, 3000)
    text = " ".join(repr(float(x)) for x in first) + f" {acceleration}\n" + "\n".join(repr(float(x)) for x in wanted)
    ours = np.array(subprocess.run([program], input=text, capture_output=True, text=True, check=True).stdout.split(), float)
    sim = Simulator(model)
    sim.reset(start, 0.0)
    theirs = []
    for goal in wanted:
        theirs.append(float(sim.q))
        sim.step(model.actuator.compute_control(goal, sim.q, sim.dq, DT), True, DT)
    return np.degrees(np.abs(ours - np.array(theirs)))


def main(program, table):
    random = np.random.default_rng(1)
    with open(table) as f:
        servos = json.load(f)
    for volts, row in servos.items():
        is_the_fit(volts, row)
        # Register 85: as LeRobot sets it, and as the factory does.
        errors = [compare(program, volts, random, a) for a in [254] * 15 + [50] * 5]
        most, mean = max(e.max() for e in errors), np.mean(errors)
        print(f"{volts}: {len(errors)} runs of 3 s, {mean:.3f} deg apart on the average, {most:.3f} deg at most")
        # A step of the encoder, which BAM does not have, is 0.088 deg.
        assert most < 1.0 and mean < 0.1


if __name__ == "__main__":
    main(*sys.argv[1:])
