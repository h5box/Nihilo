#!/usr/bin/env python3
"""kicad_parts.py PROGRAM REGISTRY SYMBOLS FOOTPRINTS [PACKAGE..]: our parts beside those of KiCad's library.

SYMBOLS and FOOTPRINTS are directories of KiCad 7: `/usr/share/kicad/symbols` and `/usr/share/kicad/footprints`, or those of an unpacked package
`kicad-symbols`. They are a referee written by other people from the same datasheets; nothing of them is taken over. PROGRAM is `nihilo`. Compared
is every part of ours whose order number begins with the name of a symbol.

Pins: names are spelled differently there (`IN+` and `INP`, `~{RESET}` and `nRESET`), so a different name alone says nothing. Printed is a name of
ours that they have as well, and at another pad.

Pads: ours are laid over the footprint that the symbol names, in whichever of the four directions fits best. Printed is a part of which a pad
covers less than 60 % of the smaller one of the two, or that has another number of pads."""
import collections
import json
import os
import pathlib
import re
import subprocess
import sys

TOKEN = re.compile(r'"((?:[^"\\]|\\.)*)"|([()])|([^\s()"]+)')


def tree(text):
    """The nested lists of a file of KiCad."""
    stack = [[]]
    for quoted, bracket, word in TOKEN.findall(text):
        if bracket == "(":
            stack.append([])
        elif bracket == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(word or quoted)
    return stack[0][0]


def named(node, word):
    return [x for x in node if isinstance(x, list) and x and x[0] == word]


def pins_below(node):
    """Pad to name, of a symbol with all its units."""
    pins = {named(pin, "number")[0][1]: named(pin, "name")[0][1] for pin in named(node, "pin")}
    for unit in named(node, "symbol"):
        pins.update(pins_below(unit))
    return pins


def library(where):
    """Name of each symbol to its pins and its footprint, `LIBRARY:NAME`."""
    known = {}
    for file in sorted(where.glob("*.kicad_sym")):
        symbols = {s[1]: s for s in named(tree(file.read_text(encoding="utf-8")), "symbol")}
        for name, symbol in symbols.items():
            like = [symbols[x[1]] for x in named(symbol, "extends")] or [symbol]
            foot = [p[2] for s in [symbol] + like for p in named(s, "property") if p[1] == "Footprint" and p[2]]
            known[name] = pins_below(like[0]), foot[0] if foot else ""
    return known


def spelled(name):
    """`~{RST}` and `nRST` alike, `IN-` and `INN` too."""
    name = re.sub(r"~\{([^}]*)\}", r"n\1", name).upper().replace("-", "N").replace("+", "P")
    return re.sub(r"[^A-Z0-9]", "", name)


def lands(file):
    """Number to the pads of a footprint, x to the right, y up, with width and height; millimetres."""
    out = collections.defaultdict(list)
    for pad in named(tree(file.read_text(encoding="utf-8")), "pad"):
        if any("Cu" in layer for layer in named(pad, "layers")[0][1:]):
            at, size = ([float(x) for x in named(pad, word)[0][1:]] for word in ("at", "size"))
            across = len(at) > 2 and round(at[2] / 90) % 2
            out[pad[1]].append((at[0], -at[1], *(size[::-1] if across else size)))
    return out


def turned(pad, quarters):
    x, y, w, h = pad
    for _ in range(quarters):
        x, y, w, h = -y, x, h, w
    return x, y, w, h


def cover(a, b):
    """What two pads have in common, as a share of the smaller one."""
    sides = [min(a[i] + a[i + 2] / 2, b[i] + b[i + 2] / 2) - max(a[i] - a[i + 2] / 2, b[i] - b[i + 2] / 2) for i in (0, 1)]
    return max(sides[0], 0) * max(sides[1], 0) / min(a[2] * a[3], b[2] * b[3])


def largest(pads):
    return max(pads, key=lambda p: p[2] * p[3])


def worst(ours, theirs):
    """The pad that lies worst, and how much of it is covered. A pad below the case has a number there and a name here."""
    theirs, lone = dict(theirs), set(ours) - set(theirs)
    spare = [pads for number, pads in theirs.items() if number not in ours]
    if len(lone) == 1 and spare:
        theirs[lone.pop()] = max(spare, key=lambda pads: largest(pads)[2] * largest(pads)[3])
    best = (-1, "")
    for quarters in range(4):
        laid = {number: [turned(pad, quarters) for pad in pads] for number, pads in ours.items()}
        # The point from which places are counted is not the same everywhere.
        gaps = [[largest(theirs[n])[i] - largest(laid[n])[i] for n in laid if n in theirs] for i in (0, 1)]
        dx, dy = ((min(g) + max(g)) / 2 if g else 0 for g in gaps)
        shares = [(max((cover((x + dx, y + dy, w, h), b) for x, y, w, h in pads for b in theirs.get(n, [])), default=0), n) for n, pads in laid.items()]
        best = max(best, min(shares))
    return best


def main(program, registry, symbols, footprints, wanted):
    theirs, met, elsewhere, laid, fits = library(symbols), 0, 0, 0, 0
    env = dict(os.environ, NIHILO_REGISTRY=str(registry.resolve()))
    for path in wanted or sorted(str(f.parent.relative_to(registry)) for f in registry.glob("*/*/package.nhl")):
        said = subprocess.run([program, "--json", "explain", path], capture_output=True, text=True, env=env, check=True).stdout
        text = (registry / path / "package.nhl").read_text(encoding="utf-8")
        rows = [line.split(",")[0].strip('"') for c in (registry / path).glob("*.csv") for line in c.read_text(encoding="utf-8").splitlines()[1:]]
        for part in [part["def"] for part in json.loads(said)["result"]["parts"]]:
            block = next((b for b in re.split(r"(?m)^(?=part )", text) if b.startswith(f"part {part['name']} ")), "")
            numbers = rows + re.findall(r'"([A-Z][A-Z0-9][\w/.\-]{3,})[ ,"]', block)
            like = [name for name in theirs if len(name) > 4 and any(n.upper().startswith(name.upper()) for n in numbers)]
            if not like:
                continue
            met, name = met + 1, max(like, key=len)
            pins, foot = theirs[name]
            places = collections.defaultdict(set)
            for pad, words in pins.items():
                for word in {words, *re.split(r"[/()]", words)}:
                    places[spelled(word)].add(pad)
            for pin in part["pins"]:
                there = places.get(spelled(pin["name"]), set())
                for pad in [pad for pad in pin["pads"] if there and pad not in there and pad in pins]:
                    elsewhere += 1
                    print(f"{path}: {part['name']} has {pin['name']} at {pad}, {name} at {', '.join(sorted(there))}")
            file = footprints / (foot.replace(":", ".pretty/") + ".kicad_mod")
            if not foot or not file.exists() or not part["footprints"]:
                continue
            laid, drawn, best = laid + 1, lands(file), (-1, "", 0)
            for ours in part["footprints"]:
                pads = collections.defaultdict(list)
                for p in ours["pads"]:
                    pads[p["num"]].append((p["x"], p["y"], p["w"], p["h"]))
                best = max(best, (*worst(pads, drawn), len(pads)))
            if best[0] >= 0.6 and best[2] == len(drawn):
                fits += 1
            else:
                print(f"{path}: {part['name']}, pad {best[1]} is covered to {best[0]:.0%}; {best[2]} pads, {foot} has {len(drawn)}")
    print(f"{met} parts have a symbol there, {elsewhere} pins stand elsewhere; {laid} have a footprint there, {fits} lie on it")


main(sys.argv[1], *map(pathlib.Path, sys.argv[2:5]), sys.argv[5:])
