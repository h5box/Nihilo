#!/usr/bin/env python3
"""Frames of joint-can as the scenarios of nihilo want them."""
import struct
NODE = 1
def cmd(counter, move=1, pos=0.0, speed=0.0, torque=0.0, limit=0.0, kp=0.0, kd=0.0, node=NODE):
    d = struct.pack("<BBihhHHH", (counter & 15) << 4 | move, 1, round(pos*1e6), round(speed*100), round(torque*100),
                    round(limit*100), round(kp*10), round(kd*100))
    return f"{0x100+node:03X}##1{d.hex()}\\n"
def req(op, tag, index, value=0, f=False, node=NODE):
    v = struct.pack("<f", value) if f else struct.pack("<I", value & 0xffffffff)
    return f"{0x200+node:03X}##1{struct.pack('<BBH', op, tag, index).hex()}{v.hex()}\\n"
def stop(node=0):
    return f"{node:03X}##1\\n"
def answer(hexbytes):
    d = bytes.fromhex(hexbytes)
    st, ver, pos, sp, tq, bus, w, b, bits, v = struct.unpack("<BBihhHbbBB", d)
    return dict(state=st & 15, counter=st >> 4, fault=ver, pos=pos*1e-6, speed=sp*0.01, torque=tq*0.01, bus=bus*0.01, winding=w, board=b, bits=bits, version=v)
CAL = ["201##102014000a8574a3d\\n", "201##10201410008eaef37\\n", "201##10201420007000000\\n",
       "201##102014300000080bf\\n", "201##10201440000000000\\n", "201##10201450037f8d934\\n"]
def calibrated(t0=90, offset=None):
    out = []
    for i, f in enumerate(CAL):
        if i == 4 and offset is not None:
            f = req(2, 1, 0x44, offset).lower().replace("\\n", "") + "\\n"
        out.append(f'    at {t0+i}ms send hub "{f}"')
    out.append(f'    at {t0+7}ms send hub "201##10401060000000000\\n"')
    return "\n".join(out)
def stream(t0, t1, every, counter0=1, **k):
    """A command each `every` ms with a counter that goes on."""
    out, c, t = [], counter0, t0
    while t <= t1:
        out.append(f'    at {t:g}ms send hub "{cmd(c, **k)}"')
        c, t = (c + 1) % 16, t + every
    return "\n".join(out), c
if __name__ == "__main__":
    assert cmd(1, torque=2, limit=3) == "101##11101000000000000c8002c0100000000\\n", cmd(1, torque=2, limit=3)
    assert cmd(1, speed=16, limit=4, kd=1) == "101##111010000000040060000900100006400\\n"
    print("frames agree with those of the device's own scenarios")
