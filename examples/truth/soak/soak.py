"""Listens to the board for hours and asks for an echo now and then: soak.py LOG HOURS. A file `stop` beside it ends it."""
import os
import sys
import time

import serial
from lines import opened, port  # lies one directory above: PYTHONPATH=..

BLOCK = b"[" + bytes(48 + i % 75 for i in range(1022)) + b"]"


def main():
    end = time.time() + 3600 * float(sys.argv[2])
    began = time.perf_counter()
    with open(sys.argv[1], "a", encoding="utf-8", buffering=1) as log:

        def note(text):
            log.write(f"{time.perf_counter() - began:.4f} {text}\n")

        note(f"begins at {time.strftime('%Y-%m-%d %H:%M:%S')}")
        s, rest, echo, asked, good, bad = None, b"", b"", None, 0, 0
        while time.time() < end and not os.path.exists("stop"):
            now = time.perf_counter()
            try:
                if s is None:
                    s = opened(port())
                    note("port open")
                data = s.read(65536)
                if asked is not None:
                    echo += data
                    if len(echo) >= len(BLOCK) or now - asked > 3:
                        good, bad = (good + 1, bad) if echo == BLOCK else (good, bad + 1)
                        if echo != BLOCK:
                            note(f"echo wrong: {len(echo)} of {len(BLOCK)} bytes, {echo[:60]!r}")
                        note(f"echo after {1000 * (now - asked):.1f} ms, {good} good, {bad} bad")
                        asked, echo = None, b""
                    data = b""
                rest += data
                while b"\n" in rest:
                    line, rest = rest.split(b"\n", 1)
                    text = line.decode("latin-1").strip()
                    note(text)
                    if text.startswith("t="):
                        # Right behind a line there is silence for ten seconds.
                        rest = b""
                        s.write(BLOCK)
                        asked = now
            except (serial.SerialException, SystemExit) as e:
                if s is not None:
                    note(f"port gone: {e}")
                    try:
                        s.close()
                    except serial.SerialException:
                        pass
                s, asked, echo, rest = None, None, b"", b""
                time.sleep(0.2)
            time.sleep(0.001)
        note("ends")


main()
