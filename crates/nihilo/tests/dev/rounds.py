"""Somebody works on a device while it runs: what is saved is there at once, and nothing that was done to it is lost."""

import json
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request

from guest import Guest, save

at, program = sys.argv[1:3]
brain, looks = Guest(at), Guest(at)
steps = brain.hello["clock"] == "steps"
looks.ask(do="listen")
brain.ask(do="listen")
hw, fw = pathlib.Path("hw/main.nhl"), pathlib.Path("fw/main.c")
done = []


def ask(**request):
    done.append(request)
    return brain.ask(**request)


def edit(file, old, new):
    text = file.read_text()
    assert text.count(old) >= 1, old
    save(file, text.replace(old, new))
    changed = looks.wait("changed", 20)
    assert changed["files"] == [str(file)], changed
    edit.said = changed
    return changed["round"]


def comes(told, number, timeout=120):
    # What was told of the rounds before is over.
    while (said := looks.wait(told, timeout))["round"] < number:
        pass
    assert said["round"] == number, said
    return said


def reference():
    """The device as the source has it now, that has been treated like this from the start."""
    lines = "".join(json.dumps(r) + "\n" for r in done)
    out = subprocess.run([program, "step"], input=lines, capture_output=True, text=True, check=True).stdout.splitlines()
    return json.loads(out[-1])


assert brain.hello["values"]["rtx.r.ohms"] == 1000 and brain.hello["round"] == 1 and not brain.hello["stale"], brain.hello
rows = looks.ask(do="rows", of=["volts V3V3"], every=0.05)["rows"]
gone = looks.ask(do="rows", of=["volts TOUCH"], every=0.05)["rows"]
ask(do="step", seconds=0.2)
ask(do="step", seconds=0.1, set={"touch.pressed": 1})
heard = ask(do="step", seconds=0.0505, set={"touch.pressed": 0})

# Another resistor
number = edit(hw, "rtx: Res(1k)", "rtx: Res(2k)")
check = comes("check", number)
assert check["ok"], check
new = comes("new", number)
assert new["hello"]["values"]["rtx.r.ohms"] == 2000 and new["left_out"] == [], new
assert abs(new["seconds"] - new["was"]) < 1e-9 and b"tip 0 touched" in bytes.fromhex(new["heard"]["term"]), new
resistor = new["took"]
if steps:
    assert abs(new["seconds"] - 0.3505) < 1e-9, new
    # It is the one that has been like this from the start, to the last digit.
    last = ask(do="step", seconds=0.1, volts=["LINK", "V3V3"] if "LINK" in new["hello"]["nets"] else ["V3V3"])
    assert last == reference(), last
    last = ask(do="step", seconds=0.1, set={"touch.pressed": 1})
    assert last == reference() and b"touched" in bytes.fromhex(last["heard"]["term"]), last

# Another comment is no other device, and nothing begins anew.
comes("same", edit(hw, "// A spark", "// The spark"))
# Neither is a longer board with another limit; and what is told about the device is as the source has it now.
for old, new in (("18mm x 40mm", "18mm x 44mm"), ("supply-current 20mA", "supply-current 25mA"), ("touched for 500ms", "touched for 600ms")):
    same = comes("same", edit(hw, old, new))
assert same["hello"]["scenarios"] == [{"name": "touched", "seconds": 0.6}], same["hello"]["scenarios"]
if steps:
    last = ask(do="step", seconds=0.01, volts=["V3V3"])
    assert last == reference(), last

# The source has a mistake: it is told where, and the last one that worked goes on.
number = edit(hw, "rtx: Res(2k)", "rtx: Rez(2k)")
check = comes("check", number)
assert not check["ok"] and any(d["span"]["file"] == "hw/main.nhl" for d in check["diagnostics"] if d["severity"] == "error"), check
late = Guest(at)
assert late.hello["stale"] and late.hello["old"]["runs"] and late.hello["check"]["ok"] is False and late.hello["name"], late.hello
before = brain.ask(do="step", seconds=0)["seconds"]
assert ask(do="step", seconds=0.01)["seconds"] > before
number = edit(hw, "Rez(2k)", "Res(2k)")
# Taken back: what runs is of these very files, and nobody has to wait for that to be told.
assert edit.said["old"]["runs"] is False, edit.said
comes("same", number)
assert not Guest(at).hello["stale"]

# The firmware
number = edit(fw, "touched", "poked")
assert comes("check", number)["ok"]
new = comes("new", number)
assert b"tip 0 poked" in bytes.fromhex(new["heard"]["term"]) and b"touched" not in bytes.fromhex(new["heard"]["term"]), new
firmware = new["took"]
number = edit(fw, "poked", "poked\" nonsense \"")
assert comes("check", number)["ok"]
failed = comes("failed", number)
assert failed["step"] == "build" and failed["diagnostics"][0].get("span", {}).get("file") == "fw/main.c", failed
assert ask(do="step", seconds=0.01)["seconds"] > new["seconds"]
comes("same", edit(fw, "poked\" nonsense \"", "poked"))

# What was pressed is not there any more, and neither is what somebody looked at.
text = hw.read_text().replace("touch: Button", "tap: Button").replace("press touch", "press tap").replace("mcu.in(touch)", "mcu.in(key)")
save(hw, text)
save(fw, fw.read_text().replace("BOARD_TOUCH", "BOARD_KEY"))
# Two files are two rounds where somebody looks between them.
seen = set()
while len(seen) < 2:
    changed = looks.wait("changed", 20)
    seen |= set(changed["files"])
number = changed["round"]
while (check := looks.wait("check", 120))["round"] != number or not check["ok"]:
    pass
new = looks.wait("new", 120)
assert new["left_out"] == ["touch.pressed"] and "tap.pressed" in new["hello"]["stimuli"], new
assert looks.wait("ended")["rows"] == gone
looks.rows.clear()
# By the clock a step counts from the last answer, which was long ago.
ask(do="step", seconds=0)
ask(do="step", seconds=0.2)
looks.ask(do="step", seconds=0)
assert {r for r, *_ in looks.rows} == {rows}, looks.rows

# After a while: a pause may be shorter, but what was pressed is pressed. Nobody waits long.
if not steps:
    ask(do="step", seconds=0.2, set={"tap.pressed": 1})
    ask(do="step", seconds=0.2, set={"tap.pressed": 0})
    for _ in range(40):
        ask(do="step", seconds=1)
        # Who never reads is taken for gone, by its own library.
        looks.ask(do="step", seconds=0)
    new = comes("new", edit(fw, "poked", "prodded"))
    said = bytes.fromhex(new["heard"]["term"])
    assert new["seconds"] <= new["was"] + 1e-9 and said.count(b"tip 0 prodded") == 1 and new["took"] < 15, new

# From the start
assert brain.ask(do="restart")["seconds"] < 0.1
assert looks.wait("back")["seconds"] < 0.1

# The page follows, with what is quick at first.
if len(sys.argv) > 3:
    had, lacked = set(), []
    while (told := looks.wait("page", 300))["round"] < number or told["lacks"]:
        had |= set(told["has"])
        lacked.append(told["lacks"])
    # It moves by the wire alone, so nobody waits for another simulation. A board may be finished before the next change, and that page lacks nothing.
    had |= set(told["has"])
    assert {"scene", "what"} <= had and not {"own", "module"} & had and set(map(tuple, lacked)) <= {("layout",), ()}, (had, lacked, told)
    own = at.replace("ws:", "http:").removesuffix("wire")
    with urllib.request.urlopen(own) as page:
        text = page.read().decode()
    some = looks.ask(do="page", blocks=["about"])
    assert set(some["page"]) == {"about"}, some
    assert looks.refused(do="page", blocks=["dance"])[0] == "T016"
    drawn = looks.ask(do="page")
    assert set(drawn["page"]) == {"about", "words", "arranged", "scene", "what", "own", "found", "report", "judged", "played"}, drawn["page"].keys()
    assert drawn["page"]["about"] == some["page"]["about"] and drawn["page"]["about"]["name"] == "lever-tip" and "connect-src ws://127.0.0.1:" in text
    assert drawn["page"]["scene"]["models"][0]["routed"] and drawn["page"]["own"] is None and drawn["page"]["played"] is None
    try:
        urllib.request.urlopen(own + "module")
        raise AssertionError("a module of what?")
    except urllib.error.HTTPError as e:
        assert e.code == 404
else:
    assert looks.refused(do="page")[0] == "T016"
if not steps:
    print(f"after a while {new['took']:.2f} s, at {new['seconds']:.1f} s of {new['was']:.1f} s")
print(f"seen after it was saved: a resistor {resistor:.2f} s, a line of the firmware {firmware:.2f} s")
