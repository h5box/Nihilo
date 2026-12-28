"""`Live` of nihilo_gym against `Simulation`: the same calls have the same answers, one over the wire and one through a pipe."""

import math
import sys

from nihilo_gym import Live, NihiloError, Simulation

address, program = sys.argv[1:3]


def brain(machine):
    out = [machine.step(0.2, volts=["hub/VBUS"])]
    start = machine.keep()
    out.append(machine.step(0.1, set={"tip/touch.pressed": 1}))
    out.append(machine.touch(place={"pivot": 0.17}))
    out += [machine.step(0.02) for _ in range(10)]
    machine.back(start)
    machine.vary({"tip/rtx.r.ohms": 1100.0})
    out += [machine.step(0.05), machine.counts(), machine.seconds]
    try:
        machine.step(0.1, volts=["nothing"])
    except NihiloError as e:
        out.append(str(e))
    return out


with Live() as wire, Live(address=address) as other, Simulation(".", program) as pipe:
    there, here = brain(wire), brain(pipe)
    assert there == here, (there, here)
    wire.restart()
    assert wire.seconds == 0 and brain(wire) == here and math.isnan(wire.pace)
    assert b"touched" in b"".join(a.get("heard", {}).get("hub/term", b"") for a in there[1:4]) and "T013" in there[-1], there
    assert wire.about["nets"] == pipe.about["nets"]
    try:
        other.step(0.1)
    except NihiloError as e:
        assert "T016" in str(e), e
    else:
        raise AssertionError("two command")
print(f"{len(there)} answers are the same")
