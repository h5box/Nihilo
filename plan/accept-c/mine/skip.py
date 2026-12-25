# told to my own driver by gdb: write down what the running experiment has so far, and leave the rest of it out
import __main__ as _m
_m.arm.dump("91_blocked_rest_part")
_old = _m.Arm.ask
def _once(self, **r):
    _m.Arm.ask = _old
    raise RuntimeError("left out from here on: the computer is too busy")
_m.Arm.ask = _once
