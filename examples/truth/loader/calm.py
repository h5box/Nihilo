"""Into the loader, and the watchdogs off before the one that the running program left behind bites.

Afterwards `esptool --chip esp32c3 --port PORT --before no-reset --after watchdog-reset write-flash 0x0 IMAGE` works."""
import struct
import time

import serial
from esptool.targets import ESP32C3ROM as C3

from lines import port


def frame(command, data):
    body = struct.pack("<BBHI", 0, command, len(data), 0) + data
    return b"\xc0" + body.replace(b"\xdb", b"\xdb\xdd").replace(b"\xc0", b"\xdb\xdc") + b"\xc0"


def poke(at, value):
    return frame(0x09, struct.pack("<IIII", at, value, 0xFFFFFFFF, 0))


def rts(s, on):
    s.rts = on
    s.dtr = s.dtr  # Windows passes RTS on only together with DTR


s = serial.Serial(port(), 115200, timeout=0, write_timeout=1)
s.dtr = False
rts(s, False)
time.sleep(0.02)
s.dtr = True
rts(s, False)
time.sleep(0.02)
began = time.perf_counter()
rts(s, True)
s.dtr = False
rts(s, True)
time.sleep(0.02)
s.dtr = False
rts(s, False)


def note(what, seconds):
    end, got = time.perf_counter() + seconds, b""
    while time.perf_counter() < end:
        got += s.read(4096)
        time.sleep(0.001)
    print(f"{time.perf_counter() - began:.3f} s", what, got[:160])
    return got


note("greeting", 0.05)
for _ in range(3):
    s.write(frame(0x08, b"\x07\x07\x12\x20" + 32 * b"\x55"))
    if b"\xc0\x01\x08" in note("sync", 0.04):
        break
s.write(
    poke(C3.RTC_CNTL_WDTWPROTECT_REG, C3.RTC_CNTL_WDT_WKEY)
    + poke(C3.RTC_CNTL_WDTCONFIG0_REG, 0)
    + poke(C3.RTC_CNTL_WDTWPROTECT_REG, 0)
    + poke(C3.RTC_CNTL_SWD_WPROTECT_REG, C3.RTC_CNTL_SWD_WKEY)
    + poke(C3.RTC_CNTL_SWD_CONF_REG, C3.RTC_CNTL_SWD_AUTO_FEED_EN)
    + poke(C3.RTC_CNTL_SWD_WPROTECT_REG, 0)
)
note("watchdogs", 0.1)
try:
    note("still there", 1.5)
except serial.SerialException as e:
    print(f"gone after {time.perf_counter() - began:.3f} s: {e}")
s.close()
