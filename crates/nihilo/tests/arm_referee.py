"""The arm SO-101 in MuJoCo on six servos of BAM (https://github.com/Rhoban/bam, Apache-2.0), for what was simulated here.

    arm_referee.py <so101.xml> < {"gear": of the package, "volts": .., "goals": [[s, [rad ..]] ..],
                                  "seen": [[s, [rad ..]] ..], "falls": [[s, [rad ..]] ..],
                                  "drops": the same}

The bodies are MuJoCo's. The servo with its friction and what joins it to MuJoCo are BAM's own, from their package. Two
things are not in BAM: the steps of the encoder, and the friction `gear` with which the package comes down to the stall
torque of the datasheet. So each way is compared twice, without it and with it.
"""
import json
import sys

import mujoco
import numpy as np
from bam.model import load_model
from bam.mujoco import MujocoController

STEP = 1e-4  # s
JOINTS = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]


class Arm:
    def __init__(self, xml, volts, gear, start, speed=0.0, powered=True):
        self.model = m = mujoco.MjModel.from_xml_path(xml)
        self.data = mujoco.MjData(m)
        m.opt.timestep = STEP
        # Links pass through each other in what this is compared with.
        m.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_CONTACT
        # Motors instead of the servos of that file, and dry friction that holds as well as a millisecond allows.
        m.actuator_gainprm[:], m.actuator_biasprm[:] = 0, 0
        m.actuator_gainprm[:, 0] = 1
        m.actuator_ctrllimited[:], m.actuator_forcelimited[:], m.jnt_actfrclimited[:] = 0, 0, 0
        m.dof_solref[:] = [2 * STEP, 1]
        m.dof_solimp[:] = [0.999, 0.9999, 0.0001, 0.5, 2]
        servo = load_model(motor_name="feetech_sts3215_12V", model="m6")
        published = servo.compute_frictions

        def frictions(motor, load, speed):
            dry, viscous = published(motor, load, speed)
            return dry + gear * np.abs(motor) ** 1.5, viscous

        servo.compute_frictions = frictions
        servo.actuator.vin, servo.actuator.kp = volts, 32
        servo.actuator.profile_acceleration = servo.actuator.register_acceleration(254, 254)
        self.data.qpos[:], self.data.qvel[:] = start, speed
        self.servo = MujocoController(servo, JOINTS, m, self.data)
        self.servo.torque_enable = powered

    def play(self, goals, looks):
        """Where it is at the times `looks`."""
        coming, path = list(goals), []
        for look in looks:
            while self.data.time < look - STEP / 2:
                while coming and coming[0][0] <= self.data.time + STEP / 2:
                    self.servo.q_target[:] = coming.pop(0)[1]
                self.servo.update()
                mujoco.mj_step(self.model, self.data)
            path.append(self.data.qpos.copy())
        return np.degrees(np.array(path))


def moves(xml, asked, gear):
    """The largest difference of each joint on its way, and that at the end, where it rests."""
    begin, start = asked["seen"][0]
    arm = Arm(xml, asked["volts"], gear, start)
    arm.servo.q_target[:] = start
    goals = [(t - begin, goal) for t, goal in asked["goals"]]
    theirs = arm.play(goals, [t - begin for t, _ in asked["seen"]])
    ours = np.degrees([row for _, row in asked["seen"]])
    apart = np.abs(ours - theirs)
    print(f"gear {gear:.3f}: moved by {np.ptp(ours, axis=0).round(1)} deg, apart {apart.mean(axis=0).round(3)} on the average,"
          f" {apart.max(axis=0).round(2)} at most, {apart[-1].round(2)} at the end")
    assert (np.ptp(ours, axis=0) > 30).all()
    return apart


def falls(xml, rows, since):
    """From `since` on, when the servos have no supply, onto the end of a joint's travel and beyond. A tenth of the time
    apart."""
    times = np.array([t for t, _ in rows])
    ours = np.array([row for _, row in rows])
    first = int(np.argmax(times > since))
    speed = (ours[first + 1] - ours[first - 1]) / (times[first + 1] - times[first - 1]) if first else 0.0
    arm = Arm(xml, 0.0, 0.0, ours[first], speed, powered=False)
    looks = times[first:] - times[first]
    theirs, ours = arm.play([], looks), np.degrees(ours[first:])
    print("falls by", (ours[-1] - ours[0]).round(1), "there", (theirs[-1] - theirs[0]).round(1), f"deg in {looks[-1]:.2f} s")
    assert np.ptp(ours, axis=0).max() > 20
    assert np.abs(ours[-1] - theirs[-1]).max() < 1
    for joint, name in enumerate(JOINTS):
        for way in 5, 10, 20:
            far = [np.abs(p[:, joint] - p[0, joint]) >= way for p in (ours, theirs)]
            assert far[0].any() == far[1].any(), (name, way)
            if far[0].any():
                here, there = (looks[np.argmax(f)] for f in far)
                print(f"  {name} by {way} deg after {here:.2f} s, there {there:.2f} s")
                assert abs(here - there) <= 0.1 * there, name


def main(xml):
    asked = json.load(sys.stdin)
    published = moves(xml, asked, 0.0)
    same = moves(xml, asked, asked["gear"])
    falls(xml, asked["falls"], 1.55)  # the emergency stop is pressed at 1.5 s
    falls(xml, asked["drops"], 0.0)
    assert same.max() < 0.5
    assert published[-1].max() < 1.0


if __name__ == "__main__":
    main(*sys.argv[1:])
