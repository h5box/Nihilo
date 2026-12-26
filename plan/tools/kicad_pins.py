#!/usr/bin/env python3
"""kicad_pins.py REGISTRY SYMBOLS: does a pin of ours stand at another pad in KiCad's library?

SYMBOLS is a directory of `.kicad_sym` files, `/usr/share/kicad/symbols` or an unpacked package `kicad-symbols`. They are a referee written by
other people from the same datasheets; nothing of them is taken over. Compared is every part of ours whose order number begins with the
name of a symbol. Names are spelled differently there (`IN+` and `INP`, `~{RESET}` and `nRESET`), so a different name alone is only counted; what is
printed is a name of ours that they have as well, and at another pad."""
import collections
import pathlib
import re
import sys

KINDS = ("ground", "power-in", "power-out", "passive", "open-drain", "bidir", "output", "input", "analog", "no-connect")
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
    known = {}
    for file in sorted(where.glob("*.kicad_sym")):
        symbols = {s[1]: s for s in named(tree(file.read_text(encoding="utf-8")), "symbol")}
        for name, symbol in symbols.items():
            like = named(symbol, "extends")
            known[name] = pins_below(symbols[like[0][1]] if like else symbol)
    return known


def spelled(name):
    """`~{RST}` and `nRST` alike, `IN-` and `INN` too."""
    name = re.sub(r"~\{([^}]*)\}", r"n\1", name).upper().replace("-", "N").replace("+", "P")
    return re.sub(r"[^A-Z0-9]", "", name)


def ours(part):
    pins = {}
    for line in re.findall(r"(?m)^\s*pin (.*)$", part):
        words = line.replace(",", " ").split()
        kind = next((i for i, w in enumerate(words) if w in KINDS), 0)
        pins.update({pad: words[kind - 1] for pad in words[: max(kind - 1, 0)]})
    return pins


def main(registry, symbols):
    theirs, met, told = library(symbols), 0, 0
    for file in sorted(registry.glob("*/*/package.nhl")):
        rows = [line.split(",")[0].strip('"') for c in file.parent.glob("*.csv") for line in c.read_text(encoding="utf-8").splitlines()[1:]]
        for part in re.split(r"(?m)^(?=part )", file.read_text(encoding="utf-8"))[1:]:
            numbers = rows + re.findall(r'"([A-Z][A-Z0-9][\w/.\-]{3,})[ ,"]', part)
            like = [name for name in theirs if len(name) > 4 and any(n.upper().startswith(name.upper()) for n in numbers)]
            pins = ours(part)
            if not like or not pins:
                continue
            met += 1
            name = max(like, key=len)
            places = collections.defaultdict(set)
            for pad, said in theirs[name].items():
                for word in {said, *re.split(r"[/()]", said)}:
                    places[spelled(word)].add(pad)
            for pad, said in pins.items():
                there = places.get(spelled(said), set())
                if there and pad not in there and pad in theirs[name]:
                    told += 1
                    print(f"{file.parent.relative_to(registry)}: {part.split()[1]} has {said} at {pad}, {name} at {', '.join(sorted(there))}")
    print(f"{met} parts have a symbol there, {told} pins stand elsewhere")


main(*map(pathlib.Path, sys.argv[1:3]))
