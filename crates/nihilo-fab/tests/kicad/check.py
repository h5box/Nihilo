"""Runs KiCad's rule check on boards and prints the findings as JSON: for every board a
list of [type, severity, [[x, y, item], ..]], in millimetres of the layout.

    check.py list-of-boards.txt"""

import ctypes
import json
import os
import re
import sys

import pcbnew

HEAD = re.compile(r"^\[(\w+)\]: (.*)")
ITEM = re.compile(r"^\s+@\((-?[\d.]+) mm, (-?[\d.]+) mm\): (.*)")


def silence():
    """Where KiCad looks for necks it gets lost in some outlines, of areas that it filled
    itself as well. It reports that and goes on, but when two threads report at once the
    library underneath ends the process. Without a handler there is no report."""
    with open("/proc/self/maps") as maps:
        libraries = {line.split()[-1] for line in maps if "/libwx_baseu-" in line}
    for path in libraries:
        ctypes.c_void_p.in_dll(ctypes.CDLL(path), "wxTheAssertHandler").value = None


def check(path):
    board = pcbnew.LoadBoard(path)
    origin = board.GetDesignSettings().GetAuxOrigin()
    report = path + ".rpt"
    pcbnew.WriteDRCReport(board, report, pcbnew.EDA_UNITS_MILLIMETRES, True)
    found = []
    with open(report) as text:
        for line in text:
            if head := HEAD.match(line):
                found.append([head[1], "", head[2], []])
            elif item := ITEM.match(line):
                x, y = float(item[1]) - origin.x / 1e6, origin.y / 1e6 - float(item[2])
                found[-1][3].append([round(x, 4), round(y, 4), item[3]])
            elif "Severity:" in line:
                found[-1][1] = line.rsplit("Severity:", 1)[1].strip()
    os.remove(report)
    return found


silence()
with open(sys.argv[1]) as boards:
    print(json.dumps([check(path.strip()) for path in boards]))
