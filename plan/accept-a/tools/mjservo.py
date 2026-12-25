"""The published arm in MuJoCo on the published servo (BAM, feetech_sts3215_12V, model m1), with or without the gear loss that
the simulated servo of the board names (`nihilo explain servo/sts3215`: loss 52.3 %).
Torque of the motor: kt/R (12 V x duty - kt w), duty = P x gain x (inner goal - angle), P = 16 as LeRobot sets it; the inner goal
follows the goal with at most 4.94 rad/s. The loss is dry friction on top: loss / (1 - loss) x |load on the shaft|."""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
import numpy as np, mujoco
from arm_model import load, gravity, JOINTS
KT, R, GAIN, ARM, VISC, FRIC, SPEED, V = 2.226, 4.062, 0.1733, 0.02798, 0.03853, 0.2, 4.94, 12.0
ACC = 254 * 100 * 2 * np.pi / 4096
class Arm:
    def __init__(self, start_deg, P=16, loss=0.523, dt=0.0005, volts=V, friction=FRIC, helped=True):
        self.helped = helped
        self.m = load(damping=VISC, friction=friction, armature=ARM, timestep=dt); self.d = mujoco.MjData(self.m)
        self.d.qpos[:] = np.radians(start_deg); mujoco.mj_forward(self.m, self.d)
        self.P, self.loss, self.dt, self.volts, self.friction = np.full(6, float(P)), loss, dt, volts, friction; self.inner = self.d.qpos.copy(); self.on = True; self.speed = np.zeros(6)
        # dry friction in MuJoCo is a soft constraint: make it stiff, so that a joint at rest does not creep
        self.m.dof_solref[:] = [2 * dt, 1.0]; self.m.dof_solimp[:] = [0.999, 0.9999, 0.0001, 0.5, 2]
    def step(self, goal_deg):
        d, m = self.d, self.m; goal = np.radians(goal_deg)
        # the servo's own ramp (BAM, STS3215Actuator.compute_control): 254 units of 100 steps/s2, at most SPEED, brakes in time
        dv = ACC * self.dt; err = goal - self.inner; dist = np.abs(err) / (dv * self.dt); n = np.floor(np.sqrt(0.25 + 2 * dist) - 0.5)
        want = np.clip(np.sign(err) * (dist / (n + 1) + n / 2) * dv, -SPEED, SPEED)
        self.speed += np.clip(want - self.speed, -dv, dv); self.inner = self.inner + self.speed * self.dt
        duty = np.clip(self.P * GAIN * (self.inner - d.qpos), -1, 1) if self.on else 0 * goal
        motor = KT / R * (self.volts * duty - KT * d.qvel) if self.on else 0 * goal
        outside = d.qfrc_passive - d.qfrc_bias                       # weight and inertia coupling seen by each joint
        # to pass on the load the gear needs load / (1 - loss): the share that is lost is dry friction
        against = d.qvel * outside <= 0; share = np.where(against, self.loss / (1 - self.loss), self.loss if self.helped else self.loss / (1 - self.loss))
        m.dof_frictionloss[:] = self.friction + share * np.abs(outside)
        d.qfrc_applied[:] = motor; mujoco.mj_step(m, d)
    @property
    def deg(self): return np.degrees(self.d.qpos)
if __name__ == "__main__":
    np.set_printoptions(precision=2, suppress=True, linewidth=150); K = KT / R * V * GAIN * 16
    print(f"holding stiffness at P 16 and 12 V: {K:.2f} Nm/rad = {K*np.pi/180:.3f} Nm/deg; stall without loss {KT/R*V:.2f} Nm, with 52.3 % loss and friction {KT/R*V*(1-0.523)-FRIC:.2f} Nm")
