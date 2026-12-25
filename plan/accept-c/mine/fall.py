"""Falls of the arm after the stop, by my own model: gates off, motor only drags. Three frictions, to see how much hangs on the estimate."""
import math, sys
import numpy as np, mujoco
from armmodel import *

def run(q0, v0, T, loose, hold=None, eta=ETA, dry=MOTOR_DRY*RATIO, payload=0.0, damp=0.0, servo_loose=True, servo_dry=.1491, ts=1e-4, every=.05, servo_kp=17.0, amps_hold=None):
    """loose: indices of joints without torque; the others are held by stiff servos at q0"""
    m = make(timestep=ts, payload=payload)
    d = mujoco.MjData(m)
    d.qpos[:] = q0; d.qvel[:] = v0
    hold = np.array(q0) if hold is None else np.array(hold)
    out = []
    n = int(round(T/ts))
    prev = np.zeros(6)
    for k in range(n+1):
        if k % int(round(every/ts)) == 0:
            out.append((k*ts, d.qpos.copy(), d.qvel.copy()))
        tau = np.zeros(6); fr = np.zeros(6)
        for i in range(6):
            if i < 3:
                if i in loose:
                    t = -damp*d.qvel[i]
                else:
                    t = np.clip(120*(hold[i]-d.qpos[i]) - 3*d.qvel[i], -8, 8)
                rotor = RATIO**2*MOTOR_J*prev[i]
                through = abs(t - rotor)
                tau[i] = t - MOTOR_VISC*RATIO**2*d.qvel[i]
                fr[i] = dry + (1-eta)*through
            else:
                if i in loose:
                    t = 0
                else:
                    t = np.clip(servo_kp*(hold[i]-d.qpos[i]), -1, 1)
                tau[i] = t - .0378*d.qvel[i]
                fr[i] = servo_dry
        m.dof_frictionloss[:] = fr
        d.qfrc_applied[:] = tau
        mujoco.mj_step(m, d)
        prev = d.qacc.copy()
    return out, m, d

if __name__ == "__main__":
    at, T = way((20, 25, -30, 20, 15, 30))
    s = at(.28)
    q0 = [a[0] for a in s]; v0 = [a[1] for a in s]
    np.set_printoptions(precision=2, suppress=True)
    for label, k in {"as the source says": {}, "no friction at all": dict(eta=1, dry=0, servo_dry=0), "friction doubled": dict(eta=.56, dry=2*MOTOR_DRY*RATIO)}.items():
        out, m, d = run(q0, v0, .5, loose=range(6), **k)
        print(label)
        for t, q, v in out:
            print(f"  +{t*1000:4.0f} ms", np.degrees(q), "deg; shoulder", round(math.degrees(v[1])), "deg/s")
