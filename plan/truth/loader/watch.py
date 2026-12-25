"""Puts the chip into its loader the way esptool does and watches how long it stays there: three times, 6 s each."""
import time

import serial
from serial.tools import list_ports

from lines import port


def there():
    return any((p.vid, p.pid) == (0x303A, 0x1001) for p in list_ports.comports())


def rts(s, on):
    s.rts = on
    s.dtr = s.dtr  # Windows passes RTS on only together with DTR


for turn in range(3):
    s = serial.Serial(port(), 115200, timeout=0)
    rts(s, False)
    s.dtr = False
    time.sleep(0.1)
    s.dtr = True
    rts(s, False)
    time.sleep(0.1)
    began = time.perf_counter()
    rts(s, True)
    s.dtr = False
    rts(s, True)
    time.sleep(0.1)
    s.dtr = False
    rts(s, False)
    log, last, heard = [], True, []
    while time.perf_counter() - began < 6:
        at = round(time.perf_counter() - began, 3)
        try:
            data = s.read(4096) if s.is_open else b""
            if data:
                heard.append((at, data))
        except serial.SerialException:
            log.append((at, "the read fails"))
            s.close()
        now = there()
        if now != last:
            log.append((at, "there" if now else "gone"))
            last = now
        time.sleep(0.005)
    print("turn", turn, log, heard)
    s.close()
    time.sleep(3)
