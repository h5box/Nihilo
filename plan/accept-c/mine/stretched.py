import sys, math; sys.path.insert(0, ".")
from fall import *
np.set_printoptions(precision=2, suppress=True)
m = make()
q = np.radians([0, 90, 0, 0, 0, 0.])
# inertia about the base axis by a unit push
def inertia(q, j):
    m = make(); d = mujoco.MjData(m); d.qpos[:] = q; m.dof_frictionloss[:] = 0; mujoco.mj_forward(m, d); a0 = d.qacc.copy(); 
    M = np.zeros((6,6)); mujoco.mj_fullM(m, d, M) if False else None
    return None
def massmatrix(q):
    m = make(); d = mujoco.MjData(m); d.qpos[:] = q; mujoco.mj_forward(m, d)
    M = np.zeros((6,6))
    for j in range(6):
        e = np.zeros(6); e[j] = 1; r = np.zeros(6); mujoco.mj_mulM(m, d, r, e); M[:, j] = r
    return M
for name, qq in (("upright", np.zeros(6)), ("stretched out", q)):
    print(name, "inertia with rotors about each axis kg m2:", np.array2string(np.diag(massmatrix(qq)), precision=4))
for label, v0 in {"at rest": [0]*6, "base at 2 rad/s": [2,0,0,0,0,0], "shoulder on its way down at 2 rad/s": [0,2,0,0,0,0]}.items():
    print("== stretched out level,", label)
    for lab, k in {"as the source says": {}, "friction doubled": dict(eta=.56, dry=2*MOTOR_DRY*RATIO)}.items():
        out, mm, d = run(q, np.array(v0, float), .5, loose=range(6), every=.1, **k)
        print(" ", lab)
        for t, qq, v in out:
            dd = mujoco.MjData(mm); dd.qpos[:] = qq; dd.qvel[:] = v; mujoco.mj_forward(mm, dd)
            J = np.zeros((3, 6)); mujoco.mj_jacSite(mm, dd, J, None, 0)
            print(f"    +{t*1000:4.0f} ms", np.degrees(qq), "deg; shoulder %.2f rad/s, base %.2f rad/s; disc at height %.0f mm, %.2f m/s" % (v[1], v[0], dd.site('disc').xpos[2]*1000, np.linalg.norm(J@v)))
