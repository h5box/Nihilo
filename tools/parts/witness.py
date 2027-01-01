#!/usr/bin/env python3
"""Whether each number that two readers agreed on stands on the page that they name.

    python3 tools/parts/witness.py DIRECTORY_OF_DOCUMENTS [plan/reading/agreed/FAMILY/NAME ..]

Two readers who agree may both be wrong: of CN3791 both had read the thresholds of another chip. The documents are found by the
SHA-256 that source.csv has, and their text comes from pdftotext; nothing of it is written anywhere. A number counts as seen in
any prefix, 130mV also as 0.13, millimetres also as inches, and as the end of `120 +- 10`. What nobody can find is counted
beside: points of a curve, and tables of which the page has less than a third, for these are drawn. What is left is for a
person. One line for each: part, table, row, column, value, page, and where else it stands.
"""

import csv
import hashlib
import os
import re
import subprocess
import sys

CELL = re.compile(r"^([-+]?\d+(?:\.\d+)?(?:e-?\d+)?)([A-Za-z%/].*)?$")
PREFIX = {"p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3, "k": 1e3, "M": 1e6, "G": 1e9}
# So few numbers on a page, or so few of those that are looked for: it is a picture.
BARE, DRAWN = 5, 1 / 3
# An inch has three decimals in a drawing.
INCH, HALF = 25.4, 0.00051
COLUMNS = ("least", "typical", "most", "low", "high", "value")


def numbers(text):
    """All numbers of a page, without signs, and the ends of each `a +- b`."""
    # The dots that lead from a name to its number are none of it.
    plain = re.sub(r"\.{2,}", " ", text.replace("\u2212", "-").replace("\u2013", "-"))
    found = set()
    for word in re.findall(r"\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d*\.\d+|\d+", plain):
        found.add(float(word.replace(",", "")))
    # A comma before the decimals, a space between thousands.
    for word in re.findall(r"(?<![\d.,])\d+,\d+(?![\d.,])", plain):
        found.add(float(word.replace(",", ".")))
    for word in re.findall(r"(?<![\d.,])\d{1,3}(?: \d{3})+(?![\d.,])", plain):
        found.add(float(word.replace(" ", "")))
    # Some of a kind side by side: 3 x 22.
    for many, one in re.findall(r"(?<![\d.])([2-9]) ?[x\u00d7*] ?(\d+(?:\.\d+)?)", plain):
        found.add(round(int(many) * float(one), 9))
    for a, b, share in re.findall(r"(\d+(?:\.\d+)?)[^\d\n%]{0,6}(?:\u00b1|\+/-|\+-)\s*(\d+(?:\.\d+)?)\s*(%?)", plain):
        a, b = float(a), float(b)
        b = a * b / 100 if share else b
        found |= {round(a - b, 9), round(a + b, 9)}
    return found


def forms(cell):
    """What may be printed for this cell, as numbers; none if it has no number."""
    found = CELL.match(cell)
    if not found:
        return []
    value = abs(float(found.group(1)))
    unit = found.group(2) or ""
    if value == 0 or unit.startswith("x"):
        return []
    steps = range(-4, 5) if unit and not unit.startswith(("C", "%")) else (0,)
    return [value * 1000.0**step for step in steps] + ([value / 60, value / 3600] if unit == "s" else [])


def stands(cell, page):
    wanted = forms(cell)
    if cell.endswith("mm") and any(abs(wanted[4] / INCH - b) <= HALF for b in page if b < 10):
        return True
    return not wanted or any(abs(a - b) <= 1e-6 * a for a in wanted for b in page)


def pages(path):
    text = subprocess.run(["pdftotext", "-layout", path, "-"], capture_output=True).stdout.decode("utf-8", "replace")
    return [numbers(page) for page in text.split("\f")]


def rows(path):
    with open(path, newline="", encoding="utf-8") as file:
        return list(csv.DictReader(file))


def judge(place, document):
    """Lines `table, row, column, cell, page, where else`, how many cells were looked at, and how many nobody can find."""
    wrong, seen, blind = [], 0, 0
    for table in ("values.csv", "limits.csv", "case.csv"):
        path = os.path.join(place, table)
        if not os.path.exists(path):
            continue
        # By page: whether a cell stands there, and its line if not.
        found = {}
        for row in rows(path):
            name = row.get("page") or ""
            if not name.isdigit() or not 0 < int(name) <= len(document):
                continue
            item = row.get("item") or row.get("what") or ""
            what = " ".join(x for x in (row.get("part"), item, row.get("pin"), row.get("condition")) if x not in (None, "", "-", "all"))
            for column in COLUMNS:
                cell = row.get(column) or ""
                if not forms(cell):
                    continue
                if item.endswith("_curve"):
                    blind += 1
                    continue
                line = None
                if not stands(cell, document[int(name) - 1]):
                    other = [str(i + 1) for i, one in enumerate(document) if stands(cell, one)]
                    line = (table[:-4], what, column, cell, name, " ".join(other[:4]) or "nowhere")
                found.setdefault(int(name), []).append(line)
        for number, lines in found.items():
            there = lines.count(None)
            if len(document[number - 1]) < BARE or table == "case.csv" and there < DRAWN * len(lines):
                blind += len(lines)
                continue
            seen += len(lines)
            wrong += [line for line in lines if line]
    return wrong, seen, blind


def documents(root):
    """Where each document lies, by its SHA-256."""
    found = {}
    for home, _, names in os.walk(root):
        for name in names:
            path = os.path.join(home, name)
            if name.lower().endswith(".pdf") and os.path.isfile(path):
                with open(path, "rb") as file:
                    found[hashlib.sha256(file.read()).hexdigest()] = path
    return found


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    root = "plan/reading/agreed"
    places = sys.argv[2:] or [os.path.join(root, a, b) for a in sorted(os.listdir(root)) for b in sorted(os.listdir(os.path.join(root, a)))]
    there = documents(sys.argv[1])
    parts = cells = pictures = lacking = 0
    for place in places:
        source = os.path.join(place, "source.csv")
        if not os.path.exists(source):
            continue
        name = next((row["value"] for row in rows(source) if row["item"] == "sha256"), None)
        if name not in there:
            lacking += 1
            continue
        parts += 1
        wrong, seen, blind = judge(place, pages(there[name]))
        cells, pictures = cells + seen, pictures + blind
        for line in wrong:
            print(",".join(["/".join(place.rstrip("/").split("/")[-2:]), *line]), flush=True)
    print("%d parts, %d numbers looked at, %d more that are drawn; %d parts whose document is not here" % (parts, cells, pictures, lacking), file=sys.stderr)


if __name__ == "__main__":
    main()
