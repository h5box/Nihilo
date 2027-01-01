#!/usr/bin/env python3
"""Writes fw/letters_data.h: letters of our own, drawn as the way of a round pen, so that one table serves every size and weight.

    python3 tools/letters.py > fw/letters_data.h

A capital is 100 high and stands on 0, a small letter is 72. What stands here is the middle of the stroke."""
import math

XH = 72


def arc(cx, cy, rx, ry, a, b):
    n = max(2, round(abs(b - a) / 22.5))
    return [(cx + rx * math.cos(math.radians(a + (b - a) * i / n)), cy + ry * math.sin(math.radians(a + (b - a) * i / n)))
            for i in range(n + 1)]


def line(*points):
    return list(points)


def way(*pieces):
    out = []
    for p in pieces:
        out += p if isinstance(p, list) else [p]
    return out


def ring(w, h, x=0, y=0):
    """Straight at the sides, round above and below."""
    r = w / 2
    return way(arc(x + r, y + h - r, r, r, 0, 180), arc(x + r, y + r, r, r, 180, 360), (x + w, y + h - r))


def dot(x, y):
    return [(x, y), (x, y)]


BOWL = ring(50, XH)
G = {
    " ": (18, []),
    "!": (0, [line((0, 100), (0, 32)), dot(0, 0)]),
    '"': (22, [line((0, 100), (0, 74)), line((22, 100), (22, 74))]),
    "#": (62, [line((18, 92), (10, 8)), line((50, 92), (42, 8)), line((2, 66), (62, 66)), line((0, 34), (60, 34))]),
    "$": (56, [way(arc(28, 75, 26, 25, 25, 270), arc(28, 25, 28, 25, 90, -155)), line((28, 114), (28, -14))]),
    "%": (80, [ring(28, 40, 0, 60), ring(28, 40, 52, 0), line((66, 100), (14, 0))]),
    "&": (64, [way((60, 0), arc(28, 80, 18, 20, 220, -40), (8, 40), arc(25, 23, 25, 23, 140, 335), (64, 46))]),
    "'": (0, [line((0, 100), (0, 74))]),
    "(": (20, [arc(40, 42, 40, 72, 122, 238)]),
    ")": (20, [arc(-20, 42, 40, 72, 58, -58)]),
    "*": (40, [line((20, 100), (20, 56)), line((1, 89), (39, 67)), line((1, 67), (39, 89))]),
    "+": (52, [line((26, 72), (26, 20)), line((0, 46), (52, 46))]),
    ",": (6, [line((6, 2), (0, -18))]),
    "-": (34, [line((0, 40), (34, 40))]),
    ".": (0, [dot(0, 0)]),
    "/": (44, [line((0, -8), (44, 108))]),
    "0": (56, [ring(56, 100)]),
    "1": (56, [line((10, 80), (34, 100), (34, 0))]),
    "2": (56, [way(arc(28, 72, 28, 28, 165, -35), (0, 0), (56, 0))]),
    "3": (56, [way(arc(27, 76, 25, 24, 150, -90), arc(27, 26, 29, 26, 90, -152)), line((16, 52), (27, 52))]),
    "4": (56, [line((42, 0), (42, 100), (0, 28), (56, 28))]),
    "5": (56, [way((50, 100), (9, 100), (5, 52), arc(27, 32, 29, 32, 125, -145))]),
    "6": (56, [ring(56, 62), arc(54, 32, 54, 70, 180, 98)]),
    "7": (56, [line((0, 100), (56, 100), (20, 0))]),
    "8": (56, [way(arc(28, 76, 25, 24, 270, -90)), way(arc(28, 26, 28, 26, 90, -270))]),
    "9": (56, [ring(56, 62, 0, 38), arc(2, 68, 54, 70, 0, -82)]),
    ":": (0, [dot(0, 62), dot(0, 6)]),
    ";": (6, [dot(6, 62), line((6, 4), (0, -16))]),
    "<": (44, [line((44, 76), (0, 46), (44, 16))]),
    "=": (48, [line((0, 58), (48, 58)), line((0, 32), (48, 32))]),
    ">": (44, [line((0, 76), (44, 46), (0, 16))]),
    "?": (48, [way(arc(24, 77, 24, 23, 165, -50), (24, 44), (24, 30)), dot(24, 0)]),
    "@": (90, [way(arc(45, 42, 45, 52, -60, -360), (90, 30), arc(77, 28, 13, 14, 0, -180), (64, 62)), ring(34, 46, 30, 18)]),
    "A": (64, [line((0, 0), (32, 100), (64, 0)), line((11, 33), (53, 33))]),
    "B": (57, [way((0, 52), (0, 100), (27, 100), arc(27, 76, 24, 24, 90, -90), (0, 52), (0, 0), (30, 0), arc(30, 26, 27, 26, -90, 90))]),
    "C": (60, [way(arc(31, 69, 31, 31, 22, 180), arc(31, 31, 31, 31, 180, 338))]),
    "D": (61, [way((0, 0), (0, 100), (26, 100), arc(26, 65, 35, 35, 90, 0), arc(26, 35, 35, 35, 0, -90), (0, 0))]),
    "E": (48, [line((48, 100), (0, 100), (0, 0), (48, 0)), line((0, 52), (42, 52))]),
    "F": (48, [line((48, 100), (0, 100), (0, 0)), line((0, 50), (42, 50))]),
    "G": (62, [way(arc(31, 69, 31, 31, 22, 180), arc(31, 31, 31, 31, 180, 360), (62, 47), (36, 47))]),
    "H": (60, [line((0, 0), (0, 100)), line((60, 0), (60, 100)), line((0, 52), (60, 52))]),
    "I": (0, [line((0, 0), (0, 100))]),
    "J": (40, [way((40, 100), (40, 24), arc(20, 24, 20, 24, 0, -165))]),
    "K": (57, [line((0, 0), (0, 100)), line((54, 100), (0, 42)), line((18, 61), (57, 0))]),
    "L": (46, [line((0, 100), (0, 0), (46, 0))]),
    "M": (74, [line((0, 0), (0, 100), (37, 36), (74, 100), (74, 0))]),
    "N": (60, [line((0, 0), (0, 100), (60, 0), (60, 100))]),
    "O": (64, [ring(64, 100)]),
    "P": (56, [way((0, 0), (0, 100), (29, 100), arc(29, 73, 27, 27, 90, -90), (0, 46))]),
    "Q": (64, [ring(64, 100), line((40, 22), (64, -6))]),
    "R": (57, [way((0, 0), (0, 100), (29, 100), arc(29, 73, 27, 27, 90, -90), (0, 46)), line((29, 46), (57, 0))]),
    "S": (56, [way(arc(28, 75, 26, 25, 25, 270), arc(28, 25, 28, 25, 90, -155))]),
    "T": (60, [line((0, 100), (60, 100)), line((30, 100), (30, 0))]),
    "U": (60, [way((0, 100), arc(30, 30, 30, 30, 180, 360), (60, 100))]),
    "V": (64, [line((0, 100), (32, 0), (64, 100))]),
    "W": (92, [line((0, 100), (23, 0), (46, 88), (69, 0), (92, 100))]),
    "X": (58, [line((0, 0), (58, 100)), line((0, 100), (58, 0))]),
    "Y": (60, [line((0, 100), (30, 46), (60, 100)), line((30, 46), (30, 0))]),
    "Z": (56, [line((0, 100), (56, 100), (0, 0), (56, 0))]),
    "[": (18, [line((18, 112), (0, 112), (0, -24), (18, -24))]),
    "\\": (44, [line((0, 108), (44, -8))]),
    "]": (18, [line((0, 112), (18, 112), (18, -24), (0, -24))]),
    "^": (44, [line((0, 66), (22, 100), (44, 66))]),
    "_": (54, [line((0, -14), (54, -14))]),
    "`": (16, [line((0, 104), (16, 88))]),
    "a": (50, [BOWL, line((50, XH), (50, 0))]),
    "b": (50, [BOWL, line((0, 100), (0, 0))]),
    "c": (48, [way(arc(25, 47, 25, 25, 35, 180), arc(25, 25, 25, 25, 180, 325))]),
    "d": (50, [BOWL, line((50, 100), (50, 0))]),
    "e": (50, [way((0, 37), (50, 37), arc(25, 47, 25, 25, 0, 180), arc(25, 25, 25, 25, 180, 322))]),
    "f": (34, [way((34, 100), arc(31, 81, 19, 19, 90, 180), (12, 0)), line((0, 68), (32, 68))]),
    "g": (50, [BOWL, way((50, XH), arc(25, -4, 25, 24, 0, -155))]),
    "h": (48, [line((0, 100), (0, 0)), way(arc(24, 48, 24, 24, 180, 0), (48, 0))]),
    "i": (0, [line((0, XH), (0, 0)), dot(0, 99)]),
    "j": (14, [way((14, XH), arc(-2, -10, 16, 18, 0, -90)), dot(14, 99)]),
    "k": (46, [line((0, 100), (0, 0)), line((43, XH), (0, 28)), line((16, 44), (46, 0))]),
    "l": (12, [way((0, 100), arc(14, 14, 14, 14, 180, 262))]),
    "m": (78, [line((0, XH), (0, 0)), way(arc(19.5, 52.5, 19.5, 19.5, 180, 0), (39, 0)), way(arc(58.5, 52.5, 19.5, 19.5, 180, 0), (78, 0))]),
    "n": (48, [line((0, XH), (0, 0)), way(arc(24, 48, 24, 24, 180, 0), (48, 0))]),
    "o": (52, [ring(52, XH)]),
    "p": (50, [BOWL, line((0, XH), (0, -28))]),
    "q": (50, [BOWL, line((50, XH), (50, -28))]),
    "r": (30, [line((0, XH), (0, 0)), arc(26, 46, 26, 26, 180, 78)]),
    "s": (44, [way(arc(22, 54.5, 20, 17.5, 25, 270), arc(22, 18.5, 22, 18.5, 90, -155))]),
    "t": (34, [way((13, 94), arc(30, 17, 17, 17, 180, 275)), line((0, XH), (32, XH))]),
    "u": (48, [way((0, XH), arc(24, 24, 24, 24, 180, 360)), line((48, XH), (48, 0))]),
    "v": (50, [line((0, XH), (25, 0), (50, XH))]),
    "w": (76, [line((0, XH), (19, 0), (38, 64), (57, 0), (76, XH))]),
    "x": (46, [line((0, 0), (46, XH)), line((0, XH), (46, 0))]),
    "y": (50, [line((0, XH), (26, 0)), way((50, XH), (23, -14), arc(8, -12, 15, 16, -20, -90))]),
    "z": (44, [line((0, XH), (44, XH), (0, 0), (44, 0))]),
    "{": (22, [way((22, 112), arc(20, 98, 12, 14, 90, 180), (8, 56), (0, 44), (8, 32), arc(20, -10, 12, 14, 180, 270), (22, -24))]),
    "|": (0, [line((0, 112), (0, -24))]),
    "}": (22, [way((0, 112), arc(2, 98, 12, 14, 90, 0), (14, 56), (22, 44), (14, 32), arc(2, -10, 12, 14, 0, -90), (0, -24))]),
    "~": (50, [line((0, 42), (10, 52), (20, 50), (30, 42), (40, 40), (50, 50))]),
}
# Marks stand above a small letter, in the middle of one that is `w` wide at 0; over a capital they go up by 28.
MARKS = {
    "grave": [line((-9, 102), (7, 88))],
    "acute": [line((-7, 88), (9, 102))],
    "circumflex": [line((-14, 88), (0, 102), (14, 88))],
    "tilde": [line((-17, 91), (-9, 98), (7, 92), (17, 99))],
    "diaeresis": [dot(-13, 97), dot(13, 97)],
    "ring": [arc(0, 99, 9, 9, 0, 360)],
    "cedilla": [line((0, 0), (2, -12), (-8, -24))],
    "slash": [line((-26, -4), (26, 76))],
}
OWN = {
    "ß": (52, [way((0, 0), arc(24, 76, 24, 24, 180, 0), (28, 56), arc(28, 28, 24, 28, 90, -110))]),
    "°": (24, [arc(12, 86, 12, 12, 0, 360)]),
    "·": (0, [dot(0, 42)]),
    "–": (52, [line((0, 40), (52, 40))]),
}
PAIRS = {}
for mark, letters in {"grave": "ÀÈÌÒÙàèìòù", "acute": "ÁÉÍÓÚÝáéíóúý", "circumflex": "ÂÊÎÔÛâêîôû", "tilde": "ÃÑÕãñõ",
                      "diaeresis": "ÄËÏÖÜäëïöüÿ", "ring": "Åå", "cedilla": "Çç", "slash": "Øø"}.items():
    plain = {"grave": "AEIOUaeiou", "acute": "AEIOUYaeiouy", "circumflex": "AEIOUaeiou", "tilde": "ANOano",
             "diaeresis": "AEIOUaeiouy", "ring": "Aa", "cedilla": "Cc", "slash": "Oo"}[mark]
    for letter, base in zip(letters, plain):
        PAIRS[letter] = (base, mark)


def stream(strokes):
    out = []
    for s in strokes:
        points = []
        for x, y in s:
            p = (round(x), round(y))
            assert -128 <= p[0] < 128 and -128 <= p[1] < 128
            if not points or p != points[-1] or len(s) == 2:
                points.append(p)
        out.append(len(points))
        for p in points:
            out += p
    return out + [0]


def main():
    order = [chr(c) for c in range(0x20, 0x7f)] + list(OWN)
    data, starts, widths = [], [], []
    for c in order:
        width, strokes = G[c] if c in G else OWN[c]
        starts.append(len(data))
        widths.append(width)
        data += stream(strokes)
    marks = {}
    for i, (name, strokes) in enumerate(MARKS.items()):
        marks[name] = i
        starts.append(len(data))
        data += stream(strokes)
    print("/* Written by tools/letters.py. */")
    print("/* clang-format off */")
    print("/* One stroke after the other: how many points, and x and y of each; 0 ends the letter. */")
    print("static const int8_t WAYS[] = {")
    for i in range(0, len(data), 24):
        print("    " + ", ".join(map(str, data[i:i + 24])) + ",")
    print("};")

    def table(kind, name, values):
        print(f"static const {kind} {name}[] = {{")
        for i in range(0, len(values), 20):
            print("    " + ", ".join(map(str, values[i:i + 20])) + ",")
        print("};")
    print("/* From 0x20 to 0x7e, then those of OWN, then the marks. */")
    table("uint16_t", "BEGINS", starts)
    table("uint8_t", "WIDTHS", widths)
    print(f"#define OWN_FIRST {len(G)}")
    print(f"#define MARK_FIRST {len(order)}")
    print(f"#define MARK_LOW {marks['cedilla']} /* from this one on they do not go up with a capital */")
    print("static const uint16_t OWN[] = {" + ", ".join(hex(ord(c)) for c in OWN) + "};")
    print("/* Letters with a mark, by their number, which stands in order. */")
    print("static const struct {\n    uint8_t code;\n    char letter;\n    uint8_t mark;\n} MARKED[] = {")
    for letter in sorted(PAIRS):
        base, mark = PAIRS[letter]
        print(f"    {{{ord(letter):#x}, '{base}', {marks[mark]}}},")
    print("};")


main()
