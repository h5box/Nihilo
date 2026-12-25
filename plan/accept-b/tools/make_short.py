#!/usr/bin/env python3
"""My copy of the device: the same board, another bench around it, and three pins by which the bench can hang the firmware."""
import os, sys, re
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import frames as F
W = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIX = len(sys.argv) > 1 and sys.argv[1] == "fix"     # with the repair that I propose
OUT = W+("/short-fix" if FIX else "/short")
src = open(W+"/device/hw/main.nhl").read()
head, rest = src.split("// Without a word on the bus nothing moves", 1)
def sub(a, b, n=1):
    global head
    assert head.count(a) == n, (a, head.count(a))
    head = head.replace(a, b)
# ----- wires of the motor come from the bench, so that they can be cut and swapped
sub("    m.T1 -- ntc_a.P\n", "")
sub("    m.U -- out_u.P\n    m.V -- out_v.P\n    m.W -- out_w.P\n", "")
sub("    mcu.in(fault, pin: PB12) -- FAULT\n", "    V3V3 -- rbrk: Res(10k) -- mcu.in(fault, pin: PB12)\n")
sub("    net FAULT\n", "    net TROUBLE\n"); sub("Res(10k) -- FAULT -- drv.nFAULT", "Res(10k) -- TROUBLE -- drv.nFAULT"); sub("    FAULT -- dbrake", "    TROUBLE -- dbrake")
if FIX: sub("    // The line may be metres long", "    STOP -- rload: Res(1k) -- GND\n    // The line may be metres long")
# ----- three spare pins that tell the firmware to misbehave
sub("    enc: As5047p\n", """    mcu.in(hang) -- rhang: Res(10k) -- GND
    mcu.in(loop) -- rloop: Res(10k) -- GND
    mcu.in(freeze) -- rfreeze: Res(10k) -- GND
    enc: As5047p
""")
# ----- the bench
h0 = head.index("    harness {")
h1 = head.index("    board {")
head = head[:h0] + """    harness {
        source: Rail
        plug: Short
        plug.A -- source.P
        plug.B -- power.PLUS
        minus: Short
        minus.A -- source.N
        minus.B -- power.MINUS
        source.N -- in.P4
        // the line of the emergency stop: 3.3 V behind a contact, which leaves the line alone when it opens
        chain: BenchSupply
        line: Cut
        line.A -- chain.P
        line.B -- in.P3
        chain.N -- in.P4
        brake: Brake
        brake.TORQUE -- TORQUE
        brake.GND -- GND
        brake.SHAFT -- m.SHAFT
        cu: Cut
        cu.A -- out_u.P
        cu.B -- m.U
        cv: Cut
        cv.A -- out_v.P
        cv.B -- m.V
        cw: Cut
        cw.A -- out_w.P
        cw.B -- m.W
        ct: Cut
        ct.A -- ntc_a.P
        ct.B -- m.T1
        xu: Link
        xu.A -- out_v.P
        xu.B -- m.U
        xv: Link
        xv.A -- out_u.P
        xv.B -- m.V
        // a phase on ground, on the plug's plus, on its neighbour
        bare: Short
        bare.A -- out_u.P
        bare.B -- power.MINUS
        hot: Short
        hot.A -- out_u.P
        hot.B -- power.PLUS
        touch: Short
        touch.A -- out_u.P
        touch.B -- out_v.P
        // broken parts of the two ways to stop
        edge_high: Link
        edge_high.A -- V3V3
        edge_high.B -- edge.A
        edge_low: Link
        edge_low.A -- GND
        edge_low.B -- edge.A
        again_high: Link
        again_high.A -- V3V3
        again_high.B -- again.Y
        middle_low: Link
        middle_low.A -- GND
        middle_low.B -- edge.Y
        permitted_high: Link
        permitted_high.A -- V3V3
        permitted_high.B -- permitted.Y
        permit_high: Link
        permit_high.A -- V3V3
        permit_high.B -- rwatch.B
        fault_cut: Cut
        fault_cut.A -- rbrk.B
        fault_cut.B -- drv.nFAULT
        stop_canh: Link
        stop_canh.A -- in.P3
        stop_canh.B -- in.P1
        stop_canl: Link
        stop_canl.A -- in.P3
        stop_canl.B -- in.P2
        // wires of the encoder
        miso_high: Link
        miso_high.A -- V3V3
        miso_high.B -- enc.MISO
        miso_low: Link
        miso_low.A -- GND
        miso_low.B -- enc.MISO
        // the firmware misbehaves
        do_hang: Link
        do_hang.A -- V3V3
        do_hang.B -- rhang.A
        do_loop: Link
        do_loop.A -- V3V3
        do_loop.B -- rloop.A
        do_freeze: Link
        do_freeze.A -- V3V3
        do_freeze.B -- rfreeze.A
        hub: CanNode(fast: 5MHz)
        hub.H -- in.P1
        hub.L -- in.P2
        hub.GND -- in.P4
    }

""" + head[h1:]
PRE = """    set source.volts 24V
    set plug.closed 1
    set minus.closed 1
    set chain.volts 3.3V
    set end.position 1
"""
out = [head]
def scenario(name, ms, body, drives=1, pre=PRE, cal=True, offset=None):
    out.append(f"scenario {name} for {ms}ms {{\n{pre}    set brake.drives {drives}\n" + (F.calibrated(20 if name.startswith('x') else 90, offset)+"\n" if cal else "") + body + "\n}\n\n")
S = F.stream
T2 = dict(torque=2, limit=3)       # 2 Nm at the joint: 4.9 A
T10 = dict(torque=4.1, limit=9)
T20 = dict(torque=8, limit=9)
SPIN = dict(speed=16, limit=4, kd=1)    # 240 rad/s of the motor
FULL = dict(speed=19.5, limit=8, kd=4)  # 292 rad/s, as fast as it is allowed to
A0 = 140
def go(t1, every=40, t0=A0, c=1, **k): return S(t0, t1, every, c, **k)[0]
at = lambda t, what: f"    at {t:g}ms set {what}\n"
NETS = ("TORQUE", "VBUS", "VIN", "SOURCE_U", "SOURCE_V", "SOURCE_W", "drv.ENABLE", "V3V3")
def E(end, *marks):
    # least and largest of each net between the marks, which the program prints beside what it expects
    m = [min(60, end-1), *marks, end]; r = "\n"
    for a, b in zip(m, m[1:]):
        for n in NETS: r += f"    expect volts {n} -99V..99V from {a:g}ms to {b:g}ms\n"
    return r + "    expect volts VBUS -99V..99V\n    expect volts VIN -99V..99V\n"

# The same bench as in mine/, everything earlier and shorter: the machine is busy. FIX: with my repair of the stop line.
QUICK = dict(speed=16, limit=8, kd=4)   # 240 rad/s of the motor, reached some 60 ms after the first command
A0 = 95
def sc(name, ms, body, drives=1, **k): scenario(name, ms, body, drives, **k)
def E(end, *marks, first=60):
    m = [min(first, end-1), *marks, end]; r = "\n"
    for a, b in zip(m, m[1:]):
        for n in NETS: r += f"    expect volts {n} -99V..99V from {a:g}ms to {b:g}ms\n"
    return r + "    expect volts VBUS -99V..99V\n    expect volts VIN -99V..99V\n"
def go(t1, every=40, t0=95, c=1, **k): return S(t0, t1, every, c, **k)[0]
_cal = F.calibrated
F.calibrated = lambda t, offset=None: _cal(45, offset)
for n in ("edge_high", "again_high", "permitted_high", "permit_high", "stop_canh", "stop_canl", "middle_low"):
    sc("way-"+n.replace("_", "-"), 175, go(170, 20, **T2)+"\n"+at(125, n+".closed 1")+at(135, "line.closed 0")+at(150, "line.closed 1")+E(175, 125, 135, 136, 140, 150, 155))
sc("way-fault-cut", 175, go(170, 20, **T2)+"\n"+at(125, "fault_cut.closed 0")+at(135, "line.closed 0")+at(150, "line.closed 1")+E(175, 125, 135, 136, 140, 150, 155))
sc("silent-speed", 360, go(176, **FULL)+"\n"+E(360, 175, 270, 290, 320), 0)
sc("miso-low", 205, go(200, 20, **QUICK)+"\n"+at(175, "miso_low.closed 1")+E(205, 175, 176, 180, 190), 0)
sc("angle-frozen", 260, go(255, 20, **QUICK)+"\n"+at(175, "do_freeze.closed 1")+E(260, 175, 180, 200, 220), 0)
for n in ("bare", "hot", "touch"):
    sc("phase-"+n, 170, go(165, 20, **T10)+"\n"+at(135, n+".closed 1")+E(170, 135, 136, 140, 150))
sc("phase-open", 215, go(210, 20, **T10)+"\n"+at(135, "cu.closed 0")+E(215, 135, 136, 145, 180))
sc("phase-open-speed", 230, go(225, 20, **QUICK)+"\n"+at(175, "cu.closed 0")+E(230, 175, 176, 185, 205), 0)
sc("sag", 260, go(255, 20, **QUICK)+"\n"+at(175, "source.volts 15V")+at(215, "source.volts 24V")+E(260, 175, 180, 215, 220), 0)
sc("comes-back", 430, go(425, **T2)+"\n"+at(125, "plug.closed 0")+at(345, "plug.closed 1")+E(430, 125, 127, 200, 345, 365, 385))
# the supply goes away and comes back, the hub goes on asking as joint-group does
sc("power-again", 330, go(325, 20, **T2)+"\n"+at(125, "source.volts 0V")+at(225, "source.volts 24V")+E(330, 125, 130, 225, 245, 270, 300))
sc("reversed", 60, at(0, "source.volts -24V")+E(60), 1, pre=PRE.replace("24V", "-24V"), cal=False)
sc("thirty-three", 215, go(210, 20, **QUICK)+"\n"+at(165, "source.volts 33V")+E(215, 165, 167, 175), 0)
sc("pulled", 270, go(265, 20, **FULL)+"\n"+at(205, "plug.closed 0")+E(270, 205, 206, 215, 235), 0)
sc("takes-nothing", 290, go(204, 20, **FULL)+"\n"+go(285, 20, t0=207, c=9, speed=0, limit=8, kd=4)+"\n"+at(0, "source.takes 0")+E(290, 205, 215, 235), 0)
sc("hang-stall", 350, go(345, 20, **T10)+"\n"+at(135, "do_hang.closed 1")+at(145, "do_hang.closed 0")+E(350, 135, 136, 280, 305, 325))
# the joint runs from some 120 ms on, so the chip has to stand still later than in hang-stall
sc("hang-run", 470, go(465, 20, **T10)+"\n"+at(160, "do_hang.closed 1")+at(170, "do_hang.closed 0")+E(470, 160, 161, 300, 330, 420))
swap = at(1, "cu.closed 0")+at(1, "cv.closed 0")+at(1, "xu.closed 1")+at(1, "xv.closed 1")
sc("swapped", 200, swap+go(195, 20, **T2)+E(200, 95, 120, 150), 0)
naked = "".join(at(0, n+".closed 0") for n in ("cu", "cv", "cw", "ct", "line"))+at(0, "enc.field 0")
R = F.req
sc("first", 260, naked
  + f'    at 60ms send hub "{R(1,1,1)}"\n'                # which number has it?
  + f'    at 70ms send hub "{R(2,2,1,5)}"\n'              # write node = 5
  + f'    at 80ms send hub "{R(1,8,1)}"\n    at 82ms send hub "{R(1,9,1,node=5)}"\n'
  + f'    at 90ms send hub "{R(4,3,5)}"\n'                # save, said to number 1
  + f'    at 92ms send hub "{R(4,4,5,node=5)}"\n'         # save, said to number 5
  + f'    at 170ms send hub "{R(1,5,1)}"\n    at 172ms send hub "{R(1,6,1,node=5)}"\n'
  + f'    at 180ms send hub "{F.cmd(1, torque=1, limit=1)}"\n    at 185ms send hub "{F.cmd(1, torque=1, limit=1, node=5)}"\n'
  + f'    at 200ms send hub "{R(4,7,1)}"\n    at 205ms send hub "{R(4,7,1,node=5)}"\n    at 220ms send hub "{F.cmd(2, torque=1, limit=1)}"\n    at 225ms send hub "{F.cmd(2, torque=1, limit=1, node=5)}"\n'
  + "    expect volts led -1V..5V from 0ms to 20ms\n    expect volts led -1V..5V from 30ms to 65ms\n    expect volts led -1V..5V from 80ms to 140ms\n    expect volts led -1V..5V from 140ms to 190ms\n    expect volts led -1V..5V from 190ms to 230ms\n    expect volts led -1V..5V from 230ms to 260ms\n    expect volts V5 -1V..9V from 60ms\n" + E(260, 180), 0, cal=False)
open(OUT+"/hw/main.nhl", "w").write("".join(out))
# ----- the rig
p = open(W+"/device/packages/rig/package.nhl").read()
p += """
// A supply of either sign, behind a diode if it takes nothing back.
part Rail {
    class harness
    brief "Supply from -40 V to 40 V, 20 mohm, that takes current back or does not"
    pin 1 P passive
    pin 2 N passive
    stimulus volts 0V -40V..40V "voltage at the terminals"
    stimulus takes 1 0..1 "it takes current back"
    model { supply s m N volts volts ohms 20mohm; diode d m P is 1e-9 n 1 rs 5mohm; switch b m P ron 1mohm closed takes }
}

part Link {
    class harness
    brief "Joins two nets that should be apart"
    pin 1 A passive
    pin 2 B passive
    stimulus closed 0 0..1 "it touches"
    model { switch s A B ron 1mohm closed closed }
}

part Cut {
    class harness
    brief "Parts two nets that should be one"
    pin 1 A passive
    pin 2 B passive
    stimulus closed 1 0..1 "it touches"
    model { switch s A B ron 1mohm closed closed }
}
"""
open(OUT+"/packages/rig/package.nhl", "w").write(p)
# ----- the firmware, with three ways to misbehave
c = open(W+"/device/fw/main.c").read()
def subc(a, b):
    global c
    assert c.count(a) == 1, (a, c.count(a))
    c = c.replace(a, b)
subc("    static bool retried, on, unguarded;\n    (void)context;\n", "    static bool retried, on, unguarded;\n    (void)context;\n    if (hal_pin_read(BOARD_HANG)) {\n        for (;;) {\n            __asm__ volatile(\"\");\n        }\n    }\n")
subc("    encoder.turn = (uint32_t)(angle & 0x3fffu) << 18;\n", "    if (!hal_pin_read(BOARD_FREEZE)) {\n        encoder.turn = (uint32_t)(angle & 0x3fffu) << 18;\n    }\n")
subc("        uint32_t ms = hal_millis();\n        listen();\n", "        uint32_t ms = hal_millis();\n        if (hal_pin_read(BOARD_LOOP)) {\n            for (;;) {\n                __asm__ volatile(\"\");\n            }\n        }\n        listen();\n")
subc("    hal_pin_mode(BOARD_PERMIT, HAL_IN);\n", "    hal_pin_mode(BOARD_PERMIT, HAL_IN);\n    hal_pin_mode(BOARD_HANG, HAL_IN);\n    hal_pin_mode(BOARD_LOOP, HAL_IN);\n    hal_pin_mode(BOARD_FREEZE, HAL_IN);\n")
open(OUT+"/fw/main.c", "w").write(c)
print(len(out)-1, "scenarios")
