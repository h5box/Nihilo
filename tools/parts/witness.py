#!/usr/bin/env python3
"""Whether each number that two readers agreed on stands on the page that they name.

    python3 tools/parts/witness.py DIRECTORY_OF_DOCUMENTS [plan/reading/agreed/FAMILY/NAME ..]

Two readers who agree may both be wrong: of CN3791 both had read the thresholds of another chip. The documents are found by the
SHA-256 that source.csv has, and their text comes from pdftotext; nothing of it is written anywhere. A number counts as seen in
any prefix, 130mV also as 0.13, millimetres also as inches, and as the end of `120 +- 10`. What nobody can find is counted
beside: points of a curve, and tables of which the page has less than a third, for these are drawn. What is left is for a
person. One line for each: part, table, row, column, value, page, and where else it stands.

What the numbers of one part say of each other needs no document, and every part is asked: the least is no more than the typical,
what switches on does so above where it switches off, a chip works within what it bears, and so on. Those lines have `strange` for the table.
"""

import csv
import hashlib
import os
import re
import subprocess
import sys

from sheet import Trouble, number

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


def si(cell):
    """The number of a cell, or None."""
    try:
        return None if cell in (None, "", "-", "?") else number(cell)
    except (Trouble, ValueError):
        return None


def strange(place):
    """What does not go together within the tables of one part: lines like those of judge()."""
    found = []
    tables = {name: rows(os.path.join(place, name + ".csv")) for name in ("values", "limits", "case") if os.path.exists(os.path.join(place, name + ".csv"))}
    for table, lines in tables.items():
        for row in lines:
            what = row.get("item") or row.get("what")
            names = ("least", "typical", "most") if table != "limits" else ("low", "high")
            there = [(one, row.get(one)) for one in names if si(row.get(one)) is not None]
            for (_, one), (_, other) in zip(there, there[1:]):
                # Below ground some tables go by the size.
                if si(one) > si(other) and not (si(one) < 0 and si(other) < 0):
                    found.append((what, row.get("condition") or row.get("pin") or "", "%s above %s" % (one, other)))
    values, limits = {}, {}
    for row in tables.get("values", []):
        values.setdefault((row["part"], row["condition"], row["item"]), row)
    for row in tables.get("limits", []):
        limits[(row["part"], row["what"], row.get("pin") or "")] = [si(row["low"]), si(row["high"])]

    def typical(row):
        return None if row is None else next((si(row[one]) for one in ("typical", "most", "least") if si(row[one]) is not None), None)

    def compare(at, low, high, text, slack=1.0):
        if low is not None and high is not None and low > high * slack + 1e-15:
            found.append((at, "", "%s: %.4g and %.4g" % (text, low, high)))

    for (part, condition, item), row in values.items():
        other = lambda name: typical(values.get((part, condition, name)))
        here = typical(row)
        if item.endswith("_rise") and item not in ("heating_rise", "case_rise") and here is not None:
            stem = item[: -len("rise")]
            fall = other(stem + "fall")
            # Only three of the same column say something of each other.
            three = [si((values.get((part, condition, stem + end)) or {}).get("typical")) for end in ("rise", "fall", "hysteresis")]
            if here > 0:
                compare(item, fall, here, "switches off above where it switches on", 1.0001)
            if None not in three and "%" not in row["typical"] and abs(three[0] - three[1] - three[2]) > 0.35 * max(three[2], abs(three[0] - three[1])):
                found.append((item, condition, "%.4g less %.4g is no hysteresis of %.4g" % tuple(three)))
        if item == "enable_low":
            compare(item, here, other("enable_high"), "low above high")
        if item == "gate_source_charge" and other("gate_charge") is not None:
            compare(item, here, other("gate_charge"), "a part above the whole")
    for (part, what, pin), (low, high) in limits.items():
        get = lambda name, at="": limits.get((part, name, at)) or limits.get(("all", name, at)) or [None, None]
        if what == "operating":
            compare("operating " + pin, high, get("absolute", pin)[1], "works above what it bears")
        if what == "junction" and high is not None:
            shut = values.get((part, "-", "shutdown_temperature")) or values.get(("all", "-", "shutdown_temperature"))
            compare("junction", high, typical(shut), "may be hotter than where it switches off")
            watts, theta = get("watts")[1], get("theta-ja")[1]
            if watts and theta:
                compare("watts", watts * theta, high - 25, "warms the junction past its limit", 1.3)
    return [("strange", *line, "", "") for line in found]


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
        for line in strange(place):
            print(",".join(["/".join(place.rstrip("/").split("/")[-2:]), *line]).rstrip(","), flush=True)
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
