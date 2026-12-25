#!/usr/bin/env python3
"""My copy of the device: the same board, another bench around it, and three pins by which the bench can hang the firmware."""
import os, sys, re
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import frames as F
W = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIX = len(sys.argv) > 1 and sys.argv[1] == "fix"     # with the repair that I propose
OUT = W+("/mine-fix" if FIX else "/mine")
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

# 1. stop at full speed, and at 20 A; closed again after 60 ms, while the hub goes on asking
scenario("stop-speed", 420, go(415, **FULL)+"\n"+at(300, "line.closed 0")+at(360, "line.closed 1")+E(420, 300, 301, 310, 360, 365), 0)
scenario("stop-twenty", 300, go(295, **T20)+"\n"+at(200, "line.closed 0")+at(250, "line.closed 1")+E(300, 200, 201, 205, 250, 255), 1)
# 2. one part of the two ways is broken before, then the line opens; with 2 Nm at a held shaft
for n in ("edge_high", "again_high", "permitted_high", "permit_high", "stop_canh", "stop_canl", "middle_low"):
    scenario("way-"+n.replace("_", "-"), 280, go(275, **T2)+"\n"+at(170, n+".closed 1")+at(200, "line.closed 0")+at(240, "line.closed 1")+E(280, 170, 200, 201, 205, 240, 245), 1)
scenario("way-fault-cut", 280, go(275, **T2)+"\n"+at(170, "fault_cut.closed 0")+at(200, "line.closed 0")+at(240, "line.closed 1")+E(280, 170, 200, 201, 205, 240, 245), 1)
# 3. the hub falls silent at full speed
scenario("silent-speed", 520, go(280, **FULL)+"\n"+E(520, 280, 380, 400, 440), 0)
# 4. encoder
scenario("miso-high", 340, go(335, **SPIN)+"\n"+at(280, "miso_high.closed 1")+E(340, 280, 281, 290, 310), 0)
scenario("miso-low", 340, go(335, **SPIN)+"\n"+at(280, "miso_low.closed 1")+E(340, 280, 281, 290, 310), 0)
scenario("angle-frozen", 400, go(395, **SPIN)+"\n"+at(280, "do_freeze.closed 1")+E(400, 280, 285, 300, 340), 0)
scenario("angle-frozen-held", 300, go(295, **T10)+"\n"+at(200, "do_freeze.closed 1")+E(300, 200, 205, 220), 0)
# 5. phases
for n in ("bare", "hot", "touch"):
    scenario("phase-"+n, 260, go(255, **T10)+"\n"+at(200, n+".closed 1")+E(260, 200, 201, 205), 1)
scenario("phase-open", 320, go(315, **T10)+"\n"+at(200, "cu.closed 0")+E(320, 200, 201, 210), 1)
scenario("phase-open-speed", 340, go(335, **SPIN)+"\n"+at(280, "cu.closed 0")+E(340, 280, 281, 290), 0)
scenario("phase-bare-speed", 340, go(335, **SPIN)+"\n"+at(280, "bare.closed 1")+E(340, 280, 281, 290), 0)
scenario("bare-from-start", 260, at(0, "bare.closed 1")+go(255, **T2)+E(260, 140, 145), 1)
# 6. supply
scenario("sag", 420, go(415, **SPIN)+"\n"+at(280, "source.volts 15V")+at(340, "source.volts 24V")+E(420, 280, 285, 340, 345), 0)
scenario("comes-back", 560, go(555, **T2)+"\n"+at(200, "plug.closed 0")+at(420, "plug.closed 1")+E(560, 200, 202, 420, 440, 480), 1)
scenario("blink", 400, go(395, **T2)+"\n"+at(200, "source.volts 0V")+at(230, "source.volts 24V")+E(400, 200, 230, 260), 1)
scenario("reversed", 60, at(0, "source.volts -24V")+E(60), 1, pre=PRE.replace("24V", "-24V"), cal=False)
scenario("thirty-three", 320, go(315, **SPIN)+"\n"+at(260, "source.volts 33V")+E(320, 260, 262, 270), 0)
# 7. the plug is pulled at full speed; a supply that takes nothing back
scenario("pulled", 420, go(415, **FULL)+"\n"+at(300, "plug.closed 0")+E(420, 300, 301, 310, 350), 0)
scenario("takes-nothing", 420, go(300, **FULL)+"\n"+go(415, t0=320, c=9, speed=0, limit=8, kd=4)+"\n"+at(0, "source.takes 0")+E(420, 300, 320, 340), 0)
# 8. the chip stands still
scenario("hang-speed", 700, go(695, **FULL)+"\n"+at(300, "do_hang.closed 1")+at(310, "do_hang.closed 0")+E(700, 300, 301, 310, 400, 450, 520), 0)
scenario("hang-stall", 560, go(555, **T10)+"\n"+at(200, "do_hang.closed 1")+at(210, "do_hang.closed 0")+E(560, 200, 201, 300, 360), 1)
scenario("loop-speed", 700, go(695, **FULL)+"\n"+at(300, "do_loop.closed 1")+at(310, "do_loop.closed 0")+E(700, 300, 310, 400, 450, 520), 0)
# 9. phases A and B swapped after the calibration; the shaft is free, the hub wants to hold a place
swap = at(1, "cu.closed 0")+at(1, "cv.closed 0")+at(1, "xu.closed 1")+at(1, "xv.closed 1")
scenario("swapped", 420, swap+go(415, **T2)+E(420, 140, 180, 220, 300), 0)
scenario("swapped-hold", 420, swap+"    at 120ms send hub \""+F.req(4, 1, 4)+"\"\n"+go(415, pos=0.05, kp=60, kd=1.5, limit=8)+E(420, 140, 180, 220, 300), 0)
# 10. the page's "first switch-on", steps 1 to 3: neither motor nor thermistor nor magnet, the line of the stop still open
naked = "".join(at(0, n+".closed 0") for n in ("cu", "cv", "cw", "ct", "line"))+at(0, "enc.field 0")
R = F.req
scenario("first", 420, naked
  + f'    at 150ms send hub "{R(1,1,1)}"\n'                # which number has it?
  + f'    at 170ms send hub "{R(2,2,1,5)}"\n'              # write node = 5
  + f'    at 190ms send hub "{R(4,3,5)}"\n'                # save, said to number 1
  + f'    at 210ms send hub "{R(4,4,5,node=5)}"\n'         # save, said to number 5
  + f'    at 300ms send hub "{R(1,5,1)}"\n    at 320ms send hub "{R(1,6,1,node=5)}"\n'
  + f'    at 340ms send hub "{F.cmd(1, torque=1, limit=1, node=5)}"\n    at 360ms send hub "{R(4,7,1,node=5)}"\n    at 380ms send hub "{F.cmd(2, torque=1, limit=1, node=5)}"\n'
  + "    expect volts led -1V..5V from 0ms to 50ms\n    expect volts led -1V..5V from 100ms to 190ms\n    expect volts led -1V..5V from 205ms to 245ms\n    expect volts led -1V..5V from 255ms to 400ms\n    expect volts V5 -1V..9V from 60ms\n" + E(420, 200), 0, cal=False)
# torque and speed
scenario("turns", 420, go(415, **FULL)+"\n"+E(420, 200, 300, 380), 0)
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
