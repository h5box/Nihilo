"""Runs a program on the real board and writes down what it says, and when.

board.py flash IMAGE             writes the image to the start of the flash of an ESP32-C3 and starts it
board.py play STEPS.json LOG     plays the steps and writes every piece that arrives, with its time

Steps, in seconds after the reset at the start of the run, which an ST-LINK does not pass on:
  {"at": 0.5, "send": "text"}   {"at": 1, "close": true}   {"at": 2, "open": true}   {"at": 3, "reset": true}
  {"at": 4, "end": true}
"""
import json
import subprocess
import sys
import time

import serial
from lines import lines, opened, port, restart


def flash(image):
    # Only a reset by the watchdog reads the pins again that say how to start.
    tool = [sys.executable, "-m", "esptool", "--chip", "esp32c3", "--port", port(), "--after", "watchdog-reset"]
    done = subprocess.run([*tool, "write-flash", "0x0", image], capture_output=True, text=True)
    said = done.stdout + done.stderr
    if "Hash of data verified" not in said:
        sys.exit(said)
    print("written and verified")
    for _ in range(40):
        time.sleep(0.25)
        try:
            opened().close()
            return
        except (serial.SerialException, SystemExit):
            pass
    sys.exit("the board did not come back")


def play(steps, log):
    steps = sorted(json.load(open(steps, encoding="utf-8")), key=lambda x: x["at"])
    name = port()
    s = opened(name)
    lines(s, False, False)
    lines(s, False, True)
    time.sleep(0.05)
    lines(s, False, False)
    began = time.perf_counter()
    heard = []

    def note(**what):
        heard.append({"at": round(time.perf_counter() - began, 4), **what})

    def listen(s):
        """The port, or None while the board is away: a reset of the whole chip unplugs it."""
        try:
            if s:
                data = s.read(65536)
                if data:
                    note(data=data.decode("latin-1"))
                return s
            s = opened(name)
            note(did="the port is back")
        except serial.SerialException:
            if s:
                note(did="the port is gone")
                try:
                    s.close()
                except serial.SerialException:
                    pass
            s = None
            time.sleep(0.01)
        return s

    closed = False
    for step in steps:
        while time.perf_counter() - began < step["at"]:
            if not closed:
                s = listen(s)
            time.sleep(0.0003)
        if "send" in step:
            try:
                s.write(step["send"].encode("latin-1"))
                note(sent=step["send"])
            except (serial.SerialException, AttributeError) as e:
                note(did=f"{step['send']!r} could not be sent: {e}")
        elif "close" in step:
            s.close()
            s, closed = None, True
            note(did="closed")
        elif "open" in step:
            s, closed = opened(name), False
            note(did="opened")
        elif "reset" in step:
            restart(s)
            note(did="reset")
        elif "end" in step:
            break
    if s:
        s.close()
    with open(log, "w", encoding="utf-8") as f:
        json.dump(heard, f)
    print(len(heard), "pieces in", log)


if __name__ == "__main__":
    if sys.argv[1:2] == ["flash"] and len(sys.argv) == 3:
        flash(sys.argv[2])
    elif sys.argv[1:2] == ["play"] and len(sys.argv) == 4:
        play(sys.argv[2], sys.argv[3])
    else:
        sys.exit(__doc__)
