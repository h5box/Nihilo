"""The same fall when the elbow's drive meets the corner of the Stand at 61 deg (W1): shoulder stopped there, elbow and wrist swing on."""
import sys, math; sys.path.insert(0, "mine")
import numpy as np, mujoco
import armmodel
from armmodel import *
x = armmodel.xml(ranges=False).replace('name="shoulder" type="hinge" axis="0 0 1"', 'name="shoulder" type="hinge" axis="0 0 1" range="-1.0647 1.0647" solreflimit="0.002 1"')
def go(label, q0, v0, T=.9, ts=1e-4, eta=ETA, dry=MOTOR_DRY*RATIO):
    m = mujoco.MjModel.from_xml_string(x.replace('timestep="0.0001"', f'timestep="{ts}"')); d = mujoco.MjData(m); d.qpos[:] = q0; d.qvel[:] = v0
    prev = np.zeros(6); best = (0,); at61 = None
    for k in range(int(T/ts)):
        tau = np.zeros(6); fr = np.zeros(6)
        for i in range(6):
            if i < 3: tau[i] = -MOTOR_VISC*RATIO**2*d.qvel[i]; fr[i] = dry+(1-eta)*abs(RATIO**2*MOTOR_J*prev[i])
            else: tau[i] = -.0378*d.qvel[i]; fr[i] = .1491
        m.dof_frictionloss[:] = fr; d.qfrc_applied[:] = tau
        v_before = d.qvel.copy(); q_before = d.qpos.copy()
        mujoco.mj_step(m, d); prev = np.clip(d.qacc, -400, 400)
        J = np.zeros((3, 6)); mujoco.mj_jacSite(m, d, J, None, 0); s = np.linalg.norm(J@d.qvel)
        if at61 is None and d.qpos[1] > 1.0647:
            e = np.zeros(6); mujoco.mj_mulM(m, d, e, v_before); at61 = (k*ts, v_before[1], .5*v_before@e, s, d.site("disc").xpos[2]); 
        if s > best[0]: best = (s, k*ts, d.site("disc").xpos.copy(), np.degrees(d.qpos.copy()))
    print(label, "| at 61 deg after %.0f ms: shoulder %.2f rad/s, %.2f J, disc %.2f m/s at z = %.3f m |" % (at61[0]*1e3, *at61[1:]), "fastest disc %.2f m/s after %.0f ms at z = %.3f m" % (best[0], best[1]*1e3, best[2][2]), "| elbow", np.round(best[3][2]))
at, T = way((20, 25, -30, 20, 15, 30)); s = at(.28)
go("stopped on the way", [a[0] for a in s], [a[1] for a in s])
go("from rest 5 deg beside upright", np.radians([0,5,0,0,0,0]), np.zeros(6), T=1.3)
