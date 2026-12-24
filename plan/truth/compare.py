"""Two records of the measuring program side by side: compare.py SIMULATED REAL"""
import sys

GROUPS = ("uart_baud", "spi_hertz", "pwm_hertz", "pin")


def pairs(path):
    found, group = [], ""
    for line in open(path, encoding="utf-8"):
        name, _, value = line.rstrip("\n").rpartition(" ")
        if not value.lstrip("-").isdigit():
            continue
        if not name.startswith(" "):
            group = f"{name}={value} " if name in GROUPS else ""
        found.append(((group if name.startswith(" ") else "") + name.strip(), int(value)))
    return found


simulated, at = pairs(sys.argv[1]), 0
for name, there in pairs(sys.argv[2]):
    match = next((k for k in range(at, len(simulated)) if simulated[k][0] == name), None)
    if match is None:
        print(f"{name:45} {'-':>12} {there:12}")
        continue
    at, here = match + 1, simulated[match][1]
    ratio = f"{there / here:8.2f}" if here else " " * 8
    same = there == here or here and abs(there / here - 1) < 0.03
    print(f"{name:45} {here:12} {there:12} {ratio}{'' if same else '  <--'}")
