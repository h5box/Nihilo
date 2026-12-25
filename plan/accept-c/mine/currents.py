"""Section 5 by hand: currents, volts lost, what comes back, from the numbers of the source (resistances, kt, ratio, efficiency)."""
import math
KT, N, ETA, DRY, VISC = .0273, 15, .78, .01289, 23.38e-6
R = .047 + 2*.0014 + .002      # winding, two transistors' worth, shunt: ohm per phase
def supply(joint_nm, joint_rad_s, v=24., board_w=1.2, lifting=True):
    """current from the supply of one joint that gives joint_nm at joint_rad_s"""
    w = joint_rad_s*N
    motor = (joint_nm/ETA if lifting else joint_nm*ETA)/N + math.copysign(DRY + VISC*w, 1)
    i = motor/KT
    p = 1.5*R*i*i + motor*w + board_w
    return i, p, p/v
print("8 Nm as the hub limits it (torque of the magnets x 15), standing and at 2 rad/s:")
for w in (0, 2):
    i = 8/N/KT; p = 1.5*R*i*i + 8/N*w*N + 1.2
    print(f"   {w} rad/s: phase current {i:.1f} A, {p:.1f} W, {p/24:.2f} A from 24 V")
for what, t, w in (("shoulder lifts the stretched arm, 2 rad/s, no acceleration", 2.93, 2), ("the same and speeds up with 8 rad/s2", 2.93+.063*8, 2), ("holds it (friction helps, gear held)", 2.93, 0),
                   ("base speeds up the stretched arm", .069*8, 2), ("elbow lifts", .41, 2)):
    i, p, a = supply(t, w); print(f"{what}: motor {i:.1f} A, {p:.1f} W, {a:.2f} A")
print("shoulder lets the stretched arm down at 2 rad/s:")
t, w = 2.93, 2; m = t*ETA/N - DRY - VISC*w*N; i = m/KT; print(f"   motor brakes with {i:.1f} A, takes {m*w*N:.1f} W from the arm, loses {1.5*R*i*i:.1f} W in the winding, gives back {m*w*N-1.5*R*i*i:.1f} W, the board itself eats 1.2 W")
rho = 1.724e-8*(1+.00393*20)
def cable(l, mm2, i): r = 2*rho*l/(mm2*1e-6); return r, r*i
for l, i in ((.25, 1.9), (.45, 1.9), (.70, 1.9), (.70, 10)):
    r, u = cable(l, 1.31, i); print(f"cable {l} m of 1.31 mm2 at 40 C: {r*1000:.1f} mohm, {u*1000:.0f} mV at {i} A (contacts: 4 x 0.6 mohm more)")
print("all three joints at 8 Nm and 2 rad/s, and three servos blocked with 1 A each at 12 V:", round(3*(1.5*R*(8/N/KT)**2 + 16 + 1.2)/24, 2), "+", round(3*12/.9/24, 2), "A")
print("for long: 10 A of phase current are", round(10*KT*N, 2), "Nm of the magnets, times", ETA, "=", round((10*KT-DRY)*N*ETA, 2), "Nm at the joint; times 0.9:", round(10*KT*N*.9, 2))
for eta, t in ((.9, 10*KT*N*.9), (.78, (10*KT-DRY)*N*ETA), (.78, 8*ETA), (1, 8)):
    print(f"   {t:.2f} Nm carry {(t-2.93)/9.81/.3597:.3f} kg at the last disc, 360 mm from the shoulder")
print("1 Nm of the wrist's servo (a third of 3 Nm) at the last disc, 120 mm from its axis:", round((1-.124)/9.81/.1197, 2), "kg")
