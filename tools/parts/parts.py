#!/usr/bin/env python3
"""Writes packages of the registry from the tables of datasheets, one directory of tables for each part.

    parts.py write TABLES.. --to DIR [--shop shop.csv]    DIR/<group>/<name>/ with its test, and DIR/prices.csv; what cannot be written is told
    parts.py check TABLES..                               the same without writing
    parts.py compare TABLES.. --registry DIR --nihilo PROGRAM    beside the packages that somebody has written by hand

TABLES is `<family>/<NAME>/`, or a directory of such. docs/PACKAGES.md, "From a table to a package", tells what stands in them.
Python 3.8 and nothing but its standard library. The same input gives the same bytes, and nothing is guessed: a part of which a number
is missing or in doubt gets no package but a line that says which."""

import importlib
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from package import PRICE_COLUMNS, cell, directory, price_key, price_rows, write  # noqa: E402
from sheet import Missing, Open, Sheet, Trouble, table  # noqa: E402

FAMILIES = {"mosfet": "mosfet", "linear-regulator": "linear_regulator", "connector": "connector", "diode": "diode", "inductor": "inductor", "bipolar": "bipolar",
            "supervisor": "supervisor", "load-switch": "load_switch",
            "zener": "zener", "tvs": "tvs", "fuse": "fuse", "ptc": "fuse", "op-amp": "op_amp", "comparator": "comparator", "analog-switch": "analog_switch", "level-shifter": "level_shifter", "cell": "cell", "cell-protector": "cell_protector", "brushless": "brushless", "motor": "motor", "stepper": "stepper", "oscillator": "oscillator", "logic": "logic",
            "step-down": "step_down", "step-up": "step_up", "buck-boost": "buck_boost",
            "charger": "charger", "led": "led", "bridge": "bridge", "crystal": "crystal", "ferrite-bead": "ferrite_bead", "choke": "choke", "reference": "reference", "can": "can", "rs485": "rs485", "rs232": "rs232", "lin": "lin", "fan": "fan", "gate-driver": "gate_driver",
            "h-bridge": "h_bridge", "hall-switch": "hall_switch", "hall-linear": "hall_linear",
            "shunt": "shunt", "ntc": "ntc", "optocoupler": "optocoupler", "digital-isolator": "digital_isolator", "relay": "relay", "switch": "switch", "temperature-sensor": "temperature_sensor", "varistor": "varistor", "isolated-converter": "isolated_converter", "efuse": "efuse", "photorelay": "photorelay", "aluminium-capacitor": "aluminium_capacitor", "current-sense-amplifier": "current_sense_amplifier"}


# What a limit in one cell cannot say, in our own words, for single order numbers.
REMARKS = table(os.path.join(os.path.dirname(os.path.abspath(__file__)), "remarks.csv"))


def homes(places):
    out = []
    for place in places:
        out += sorted(home for home, _, files in os.walk(place) if "source.csv" in files)
    return out


def package(home, shop):
    """(path below the registry, {file: text}, notes, rows of prices.csv); raises Trouble."""
    sheet = Sheet(home)
    if sheet.family not in FAMILIES:
        raise Trouble("nobody has written the family `%s` yet" % sheet.family)
    family = importlib.import_module(FAMILIES[sheet.family])
    sold = {row["number"] for row in shop}
    rows = [row for row in sheet.numbers if row["value"] in sold] or sheet.numbers[:1]
    path = family.GROUP + "/" + directory(sheet.name)
    parts, notes = [], []
    for row in rows:
        try:
            part = family.build(sheet, row)
            if row["unused"]:
                raise Missing("a use for %s, by which %s is chosen" % (", ".join(sorted(row["unused"])), row["value"]))
            part.path = path
            part.notes += [one["text"] for one in REMARKS if one["number"] == row["value"]]
            if sheet.once:
                part.estimate("Read by one person only so far, where all else was read by two: %s." % ", ".join("%s (page %s)" % (item.replace("_", " "), page) for item, page in sheet.once))
            parts.append(part)
        except Trouble as why:
            if row is rows[0]:
                raise
            notes.append("%s is left out, %s: %s" % (row["value"], type(why).__name__.lower(), why))
    # A table has `_` for a blank, and some numbers have a real one: only who has seen what is ordered knows.
    exact = {row["number"]: row["mpn"] for row in shop if row.get("mpn")}
    for part in parts:
        number = part.product.number
        if number in exact:
            part.brief, part.product.number = part.brief.replace(number, exact[number]), exact[number]
    shop = [dict(row, number=exact.get(row["number"], row["number"])) for row in shop]
    rows = [dict(row, value=exact.get(row["value"], row["value"])) for row in rows]
    unread = sheet.open_cells()
    if unread:
        notes.append("not needed, and still open: " + ", ".join(dict.fromkeys(unread)))
    if not any(row.get("usd") for row in shop if row["number"] in {r["value"] for r in rows}):
        notes.append("no price")
    title = parts[0].brief.split(", ", 1)[-1] + ("; and %d more" % (len(parts) - 1) if len(parts) > 1 else "")
    return path, write(parts, shop, title[0].upper() + title[1:], getattr(parts[0], "bench", family.bench)), notes, price_rows(parts, shop)


def by_hand(path):
    if not os.path.exists(path):
        return False
    with open(path, encoding="utf-8") as file:
        return "Written by tools/parts" not in file.read()


def save(files, home):
    for path, text in sorted(files.items()):
        path = os.path.join(home, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as file:
            file.write(text)


def keep_prices(rows, path):
    """Puts these rows in the place of those with the same number, unless somebody has looked later, and leaves all others."""
    above = "# What parts cost, docs/PARTS.md: USD a piece from so many pieces on, as the shop showed it on that day.\n"
    known = {}
    for row in table(path) + rows:
        if row["as_of"] >= known.get(price_key(row), row)["as_of"]:
            known[price_key(row)] = row
    lines = [",".join(PRICE_COLUMNS)] + [",".join(cell(row[c]) for c in PRICE_COLUMNS) for _, row in sorted(known.items(), key=lambda x: x[0])]
    save({os.path.basename(path): above + "\n".join(lines) + "\n"}, os.path.dirname(path))


def main(words):
    options, places = {}, []
    words = list(words)
    while words:
        word = words.pop(0)
        if word in ("--to", "--shop", "--registry", "--nihilo") and words:
            options[word] = words.pop(0)
        else:
            places.append(word)
    if not places or places[0] not in ("write", "check", "compare") or places[0] == "write" and "--to" not in options:
        sys.exit(__doc__)
    if places[0] == "compare":
        from compare import compare
        return compare(homes(places[1:]), options["--registry"], options["--nihilo"], package)
    shop, done, failed = table(options["--shop"]) if "--shop" in options else [], 0, 0
    prices = []
    for home in homes(places[1:]):
        name = "/".join(os.path.normpath(home).split(os.sep)[-2:])
        try:
            path, files, notes, sold = package(home, shop)
        except Trouble as why:
            print("%s: no package, %s: %s" % (name, type(why).__name__.lower().replace("trouble", "refused"), why))
            unread = Sheet(home).open_cells() if isinstance(why, Open) else []
            if unread:
                print("    all that is open: " + ", ".join(dict.fromkeys(unread)))
            failed += 1
            continue
        target = os.path.join(options.get("--to", ""), path)
        if places[0] == "write":
            if by_hand(os.path.join(target, "package.nhl")):
                print("%s: no package, %s was written by hand and stays" % (name, path))
                failed += 1
                continue
            save(files, target)
            prices += sold
        done += 1
        for note in notes:
            print("%s: %s" % (name, note))
    if prices:
        keep_prices(prices, os.path.join(options["--to"], "prices.csv"))
    print("%d packages, %d parts without one" % (done, failed))
    return failed > 0 if places[0] == "check" else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
