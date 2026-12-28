"""A device that has a mistake when `nihilo dev` begins."""

import json
import pathlib
import time

from guest import Guest, save

wire = pathlib.Path("build/dev/wire")
while not wire.exists() or not wire.read_text().endswith("/wire"):
    time.sleep(0.05)
guest = Guest(wire.read_text())
assert guest.hello["name"] is None and guest.hello["terminals"] == [] and guest.hello["protocol"] == 1, guest.hello
guest.ask(do="listen")
check = Guest(wire.read_text()).hello["check"]
if check is None:
    check = guest.wait("check", 60)
assert not check["ok"] and "hw/main.nhl" in json.dumps(check["diagnostics"]), check
assert guest.refused(do="step", seconds=0.1)[0] == guest.refused(do="rows", of=["volts hub/VBUS"], every=0.1)[0] == "T016"
save(pathlib.Path("hw/main.nhl"), pathlib.Path("good").read_text())
new = guest.wait("new", 300)
assert new["hello"]["name"] == "lever" and new["was"] == 0 and new["seconds"] == 0, new
assert guest.ask(do="step", seconds=0.1)["seconds"] >= 0.1
