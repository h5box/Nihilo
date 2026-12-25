import sys, math; sys.path.insert(0, "mine")
from fall import *
import armmodel
np.set_printoptions(precision=1, suppress=True)
def go(label, q0, v0, T=1.2, **k):
    # no stop at the end of the range: the table is at z = 0
    orig = armmodel.xml
    out, mm, d = run_free(q0, v0, T, **k)
    top = 0; hit = None
    for t, q, v in out:
        dd = mujoco.MjData(mm); dd.qpos[:] = q; dd.qvel[:] = v; mujoco.mj_forward(mm, dd)
        J = np.zeros((3, 6)); mujoco.mj_jacSite(mm, dd, J, None, 0); s = np.linalg.norm(J@v); z = dd.site("disc").xpos[2]
        M = np.zeros((6,6))
        e = np.zeros(6); mujoco.mj_mulM(mm, dd, e, v); E = .5*v@e
        if z < 0: hit = (t, q, v, s, E); break
        last = (t, q, v, s, E)
    h = hit or last
    print(f"{label}: {'the disc meets the table' if hit else 'after'} {h[0]*1000:.0f} ms, shoulder {math.degrees(h[1][1]):.0f} deg, elbow {math.degrees(h[1][2]):.0f}, {h[2][1]:.2f} rad/s, disc {h[3]:.2f} m/s, {h[4]:.2f} J in all bodies and rotors")
def run_free(q0, v0, T, **k):
    global make
    import fall
    old = fall.make
    fall.make = lambda **kw: old(ranges=False, **kw)
    try: return fall.run(np.array(q0), np.array(v0), T, loose=range(6), every=.01, **k)
    finally: fall.make = old
at, T = way((20, 25, -30, 20, 15, 30)); s = at(.28); q0 = [a[0] for a in s]; v0 = [a[1] for a in s]
go("stop on the way (the page's own case), gates off, friction of the source", q0, v0)
go("the same, friction doubled", q0, v0, eta=.56, dry=2*MOTOR_DRY*RATIO)
go("the same, friction halved", q0, v0, eta=.89, dry=.5*MOTOR_DRY*RATIO)
z = np.zeros(6); lvl = z.copy(); lvl[1] = math.pi/2
go("from rest, stretched out level, gates off", lvl, z)
go("from rest 5 deg beside upright, gates off", np.radians([0,5,0,0,0,0]), z, T=2.5)
R = .047 + .0014 + .002
c = .0273**2/(1.5*R)*225
print("three phases shorted: damping at the joint", round(c,2), "Nm s/rad")
go("stop on the way, phases shorted", q0, v0, damp=c, T=2.5)
go("from rest, level, phases shorted", lvl, z, damp=c, T=2.5)
go("stop on the way, what the source calls damp (2 Nm s/rad)", q0, v0, damp=2, T=2.5)
