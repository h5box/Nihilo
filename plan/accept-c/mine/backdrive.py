"""The simulated fall against my model when the losses of the gear are counted from the side that drives (the falling arm):
torque at the joint = (dry friction of the motor x 15 + rotor) / efficiency, as for a gear that is driven backwards."""
import sys, csv, math; sys.path.insert(0, "mine")
import numpy as np, mujoco
from armmodel import *
J = ["turn", "shoulder", "elbow", "nod", "aside", "roll"]
def run(q0, v0, T, ts=1e-4, every=.01, stop=None):
    m = make(timestep=ts, ranges=False); d = mujoco.MjData(m); d.qpos[:] = q0; d.qvel[:] = v0; prev = np.zeros(6); out = []
    site = mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_SITE, "disc")
    for k in range(int(round(T/ts))+1):
        if k % int(round(every/ts)) == 0: out.append((k*ts, d.qpos.copy(), d.qvel.copy(), d.site_xpos[site].copy()))
        fr = np.zeros(6); tau = np.zeros(6)
        for i in range(6):
            if i < 3:
                rotor = abs(RATIO**2*MOTOR_J*prev[i])
                # speeding up: the load drives the rotor (loss 1/eta-1); slowing down: the rotor drives the load (loss 1-eta)
                speeding = prev[i]*d.qvel[i] > 0
                if speeding: fr[i] = MOTOR_DRY*RATIO/ETA + (1/ETA-1)*rotor
                else: fr[i] = MOTOR_DRY*RATIO/ETA*0 + MOTOR_DRY*RATIO*ETA + (1-ETA)*rotor
                tau[i] = -MOTOR_VISC*RATIO**2*d.qvel[i]/ETA
            else:
                fr[i] = .1491; tau[i] = -.0378*d.qvel[i]
        m.dof_frictionloss[:] = fr; d.qfrc_applied[:] = tau
        mujoco.mj_step(m, d); prev = d.qacc.copy()
        if stop is not None and d.site_xpos[site][2] < stop:
            vel = np.zeros(6); mujoco.mj_objectVelocity(m, d, mujoco.mjtObj.mjOBJ_SITE, site, vel, 0)
            return out, (k*ts, np.linalg.norm(vel[3:]), d.qvel[1], math.degrees(d.qpos[1]))
    return out, None
if __name__ == "__main__":
    rows = []
    for f in sys.argv[1:]: rows += [r for r in csv.DictReader(open(f))]
    t0 = float(rows[0]["t"]); s = rows[0]
    q = lambda r: np.array([float(r[j+"_deg"]) for j in J]); w = lambda r: np.array([float(r[j+"_degs"]) for j in J])
    np.set_printoptions(precision=1, suppress=True)
    out, _ = run(np.radians(q(s)), np.radians(w(s)), .4)
    for t, a, v, x in out[::4]:
        r = min(rows, key=lambda r: abs(float(r["t"]) - t0 - t))
        print("+%3.0f ms simulated" % (t*1e3), q(r), "mine", np.degrees(a), "shoulder deg/s", round(w(r)[1]), round(math.degrees(v[1])))
    out, hit = run(np.radians(q(s)), np.radians(w(s)), 1.2, stop=0.0)
    print("disc meets the table (z = 0) after %.3f s with %.2f m/s, shoulder %.1f rad/s at %.0f deg" % hit)
