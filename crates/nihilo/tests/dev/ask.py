"""Somebody types `nihilo dev` where one runs already: it says how that one is, and everything that was saved before counts."""

import json
import os
import pathlib
import subprocess
import sys
import time

from guest import Guest

at, program = sys.argv[1:3]
fw, hw = pathlib.Path("fw/main.c"), pathlib.Path("hw/main.nhl")
wire = pathlib.Path("build/dev/wire")


def asks(*args, code=0):
    out = subprocess.run([program, "--json", "dev", *args], capture_output=True, text=True, timeout=120)
    assert out.returncode == code, (out.returncode, out.stdout, out.stderr)
    return json.loads(out.stdout)


def reads(*args, code=0):
    out = subprocess.run([program, "dev", *args], capture_output=True, text=True, timeout=120)
    assert out.returncode == code, (out.returncode, out.stdout, out.stderr)
    assert len(out.stdout.splitlines()) <= 40 and not out.stderr, (out.stdout, out.stderr)
    return out.stdout


brain = Guest(at)
brain.ask(do="step", seconds=0.2, set={"touch.pressed": 1})
now = asks()
assert (now["ok"], now["round"], now["running"], now["failed"], now["not_heeded"]) == (True, 1, 1, None, []), now
assert now["check"]["ok"] and now["seconds"] > 0.1 and now["how"]["port"] == int(at.split(":")[2].split("/")[0]), now
assert now["heard"]["term"] == {"text": "tip 0 touched\n", "cut": 0}, now["heard"]
assert {"id": "touch.pressed", "kind": "button", "value": 1} in now["seen"], now["seen"]
# What has been told is not told again, and this one did not begin another.
assert asks()["heard"] == {} and wire.read_text() == at
brain.ask(do="step", seconds=0.2, set={"touch.pressed": 0})
text = reads("--steps", "--port", "8000")
assert text.startswith("round 1 runs, at ") and "--steps, --port are not heeded" in text and "by the clock" in text, text

# Saved, and asked at once, twenty times: the answer is always about what was saved last. The new text is as long as the old one, and some are
# saved at the very same time as the system's clock has it.
source, said = fw.read_text(), "touched"
for i in range(20):
    source = source.replace(said, f"poked{i:02}")
    said = f"poked{i:02}"
    before = fw.stat()
    fw.write_text(source)
    if i % 2:
        os.utime(fw, ns=(before.st_atime_ns, before.st_mtime_ns))
    now = asks()
    assert now["ok"] and now["round"] == now["running"] == i + 2 and now["heard"]["term"]["text"] == f"tip 0 {said}\n", (i, now)

# A mistake: the words of `nihilo check`, and the last one that worked goes on.
hw.write_text(hw.read_text().replace("rtx: Res(1k)", "rtx: Rez(1k)"))
now = asks(code=1)
assert not now["ok"] and now["round"] == 22 and now["running"] == 21 and now["seconds"] > 0, now
text = reads(code=1)
check = subprocess.run([program, "check"], capture_output=True, text=True)
words = [line for line in (check.stdout + check.stderr).splitlines() if "Rez" in line]
assert words and all(line in text for line in words), (words, text)
assert text.startswith("round 22 does not run; round 21 goes on"), text
hw.write_text(hw.read_text().replace("Rez(1k)", "Res(1k)"))

# The compiler of the firmware has something to say.
fw.write_text(source + "\nnonsense\n")
now = asks(code=1)
assert now["check"]["ok"] and now["failed"]["step"] == "build" and "nonsense" in now["failed"]["text"], now
fw.write_text(source)
assert asks()["failed"] is None

# The same stands in a file that is never half there, after each round and without being asked.
written = pathlib.Path("build/dev/now.json")
hw.write_text(hw.read_text().replace("rtx: Res(1k)", "rtx: Res(3k)"))
until = time.monotonic() + 60
while (now := json.loads(written.read_text()))["round"] != 25 or not now["ok"]:
    assert time.monotonic() < until, now
    time.sleep(0.005)
assert now["running"] == 25 and f"{said}" in now["heard"]["term"]["text"], now

# What has no place any more.
hw.write_text(hw.read_text().replace("touch: Button", "tap: Button").replace("press touch", "press tap").replace("mcu.in(touch)", "mcu.in(key)"))
fw.write_text(source.replace("BOARD_TOUCH", "BOARD_KEY"))
now = asks()
assert now["ok"] and now["left_out"] == ["touch.pressed"] and asks()["left_out"] == [], now
# The page has something to say to it.
pathlib.Path("build/dev/notes.json").write_text('[{"text": "too bright"}]')
assert asks()["notes"] == [{"text": "too bright"}] and "too bright" in reads()
print(reads())
