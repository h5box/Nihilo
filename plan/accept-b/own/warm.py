"""How much current motor and board bear for good at stall, by hand: both take their current back when warm (main.c: board 70..85 C, motor 65..80 C)."""
SIG = 5.67e-8
def motor(I, room, rh=4.55, rw=0.5, R25=0.047):
    T = room
    for _ in range(200):
        P = 1.5*I*I*R25*(1+3.93e-3*(T-25)); T = room+P*(rh+rw)
    return P, room+P*rh, T                       # W, housing, winding (mean of the phases)
def board(I, room, housing, gap=5e-3):
    P = 0.55+0.67+0.103*I+0.0033*I*I             # the 5 V, gates and driver, switching (1.03 W at 10 A), conduction and shunts (0.33 W at 10 A)
    A, Am = 4.54e-3, 3.1e-3                      # face of the disc, face of the motor
    T = room+30
    for _ in range(100):
        out = A*(5.5+0.9*4*SIG*((T+room)/2+273)**3)
        to_motor = 0.0 if housing is None else Am*(0.028/gap+0.75*4*SIG*((T+housing)/2+273)**3)
        other = out if housing is None else 0.0   # nothing behind it: both faces are free
        T = (P+out*room+other*room+(to_motor*housing if housing is not None else 0))/(out+other+to_motor)
    return P, T
allowed = lambda T, warm, hot: 20*min(1, max(0, (hot-T)/(hot-warm)))
for room in (25, 40):
    for behind in (False, True):
        lo, hi = 0.0, 20.0
        for _ in range(50):
            I = (lo+hi)/2
            Pm, Th, Tw = motor(I, room); Pb, Tb = board(I, room, Th if behind else None)
            ok = min(allowed(Tw, 65, 80), allowed(Tb, 70, 85) if behind else 20) > I
            lo, hi = (I, hi) if ok else (lo, I)
        print("room %d C, %s: settles at %.1f A; motor %.1f W, housing %.0f, winding %.0f C; board %.1f W, %.0f C" % (room, "board 5 mm behind the motor" if behind else "motor alone, board in the open ", I, Pm, Th, Tw, Pb, Tb))
    Pm, Th, Tw = motor(10, room); print("   at 10 A held by force: winding %.0f C, board %.0f C behind the motor, %.0f C in the open" % (Tw, board(10, room, Th)[1], board(10, room, None)[1]))
