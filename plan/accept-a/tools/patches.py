"""My changes to a copy of the harness, never to the board itself. usage: patches.py DIR name [name ..]"""
import pathlib, sys
f = pathlib.Path(sys.argv[1]) / "hw/main.nhl"; s = f.read_text()
def swap(a, b):
    global s; assert s.count(a) == 1, (s.count(a), a); s = s.replace(a, b)
for name in sys.argv[2:]:
    if name == "chain-data":       # one cable from servo to servo: the data wire between servo 2 and 3 breaks, 3..6 are behind it
        for j in ("wrist", "roll", "gripper"): swap(f"{j}.SIGNAL -- SERVO\n", "\n"); swap("        wire: Contact\n", f"        wire: Contact\n        {j}.SIGNAL -- wire.A\n") if s.count("        wire: Contact\n") == 1 else None
    elif name == "chain-cable":    # the whole cable between servo 2 and 3: data and 12 V of 3..6
        for j in ("wrist", "roll", "gripper"): swap(f"    {j}.VCC -- VSERVO; {j}.GND -- GND; {j}.SIGNAL -- SERVO\n", f"    {j}.GND -- GND\n")
        swap("    elbow.VCC -- VSERVO; elbow.GND -- GND\n", "    elbow.GND -- GND\n")
        swap("        wire: Contact\n", "        wire: Contact\n        power34: Contact\n        VSERVO -- power34.A\n" + "".join(f"        {j}.VCC -- power34.B\n" for j in ("elbow", "wrist", "roll", "gripper")) + "".join(f"        {j}.SIGNAL -- wire.A\n" for j in ("wrist", "roll", "gripper")))
    elif name == "c001":           # servo 4 is the one for 7.4 V that the parts list of the SO-101 names
        swap("wrist: Sts3215C018(id: 4, angle: 50)", "wrist: Sts3215C001(id: 4, angle: 50)")
    elif name == "rated8":         # the same servo, but its register says that it bears 8 V: C001 itself is refused by the compiler (C003)
        swap("wrist: Sts3215C018(id: 4, angle: 50)", "wrist: Sts3215C018(id: 4, angle: 50, volts_max: 8V)")
    elif name == "dead-switch":    # the switching transistor dies with a short: drain to source
        swap("        estop: Contact\n", "        estop: Contact\n        dead: Contact\n        VIN -- dead.A\n        SOURCES -- dead.B\n")
    elif name == "dead-both":      # both transistors dead
        swap("        estop: Contact\n", "        estop: Contact\n        dead: Contact\n        VIN -- dead.A\n        SWITCHED -- dead.B\n")
    elif name == "leak":           # the switching transistor leaks 0.5 uA at 12 V, what its maker calls typical: four open contacts of 100 Mohm
        swap("        estop: Contact\n", "        estop: Contact\n" + "".join(f"        leak{k}: Contact\n        VIN -- leak{k}.A\n        SOURCES -- leak{k}.B\n" for k in range(1, 5)))
    elif name == "stop-touch":     # the two wires of the stop's cable touch
        swap("        estop: Contact\n", "        estop: Contact\n        touch: Contact\n        stop.P1 -- touch.A\n        stop.P2 -- touch.B\n")
    else: raise SystemExit("unknown patch " + name)
f.write_text(s)
