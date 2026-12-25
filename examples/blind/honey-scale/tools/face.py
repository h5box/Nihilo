#!/usr/bin/env python3
"""Draws the digits and letters of the display and writes them as a table in C.

    python3 tools/face.py [FONT.ttf]

The pictures come from DejaVu Sans Bold (free licence, https://dejavu-fonts.github.io), made
narrower and hand-checked in face.png. fw/face.h is what the firmware shows; the copy beside the
bench is what the simulated eye reads the display with.
"""
import os
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONT = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
DIGIT_W, DIGIT_H = 29, 64
LETTER_W, LETTER_H = 12, 16
LETTERS = " !,-.0123456789:?ABCDEFGHIJKLMNOPQRSTUVWXYZgk"


def glyph(ch, w, h, ink_w, ink_h, base, wide=False):
    """One character, `ink_w` x `ink_h` at most, its lower edge at row `base`."""
    big = 400
    font = ImageFont.truetype(FONT, big)
    im = Image.new("L", (big * 2, big * 2), 0)
    ImageDraw.Draw(im).text((big // 2, big // 4), ch, font=font, fill=255)
    box = im.getbbox()
    out = Image.new("1", (w, h), 0)
    if box is None:
        return out
    cap = ImageDraw.Draw(im).textbbox((0, 0), "0", font=font)
    cap_h, cap_w = cap[3] - cap[1], cap[2] - cap[0]
    line = big // 4 + cap[3]  # where the digits stand
    sy = ink_h / cap_h
    sx = ink_w / cap_w
    cut = im.crop(box)
    gw = max(1, min(ink_w, round((box[2] - box[0]) * sx)))
    gh = max(1, round((box[3] - box[1]) * sy))
    small = cut.resize((gw, gh), Image.LANCZOS).point(lambda v: 255 if v > 110 else 0)
    x = (w - gw) // 2
    y = round(base + (box[3] - line) * sy) - gh
    out.paste(small.convert("1"), (x, max(0, min(h - gh, y))))
    return out


def columns(im):
    w, h = im.size
    px = im.load()
    return [sum((1 << b) for b in range(8) if px[x, p * 8 + b]) for p in range(h // 8) for x in range(w)]


def table(name, rows, width):
    s = "static const uint8_t %s[%d][%d] = {\n" % (name, len(rows), width)
    for r in rows:
        s += "    {" + ", ".join("0x%02x" % b for b in r) + "},\n"
    return s + "};\n"


digits = [glyph(c, DIGIT_W, DIGIT_H, 26, 58, 61) for c in "0123456789"]
minus = Image.new("1", (DIGIT_W, DIGIT_H), 0)
ImageDraw.Draw(minus).rectangle((4, 29, 24, 36), fill=1)
digits.append(minus)
letters = [glyph(c, LETTER_W, LETTER_H, 9 if c.isdigit() else 10, 12, 13) for c in LETTERS]

text = """/* Made by tools/face.py; change it there. Pages of 8 rows, the lowest bit at the top, as the
 * display wants them. */
#ifndef FACE_H
#define FACE_H

#include <stdint.h>

#define FACE_DIGIT_WIDTH %d /* columns of 8 pages; 10 is the minus sign */
#define FACE_LETTER_WIDTH %d /* columns of 2 pages */
#define FACE_LETTERS "%s"

""" % (DIGIT_W, LETTER_W, LETTERS)
text += table("face_digit", [columns(d) for d in digits], DIGIT_W * 8) + "\n"
text += table("face_letter", [columns(l) for l in letters], LETTER_W * 2) + "\n#endif\n"
for path in ("../fw/face.h", "../packages/world/honey-bench/face.h"):
    with open(os.path.join(HERE, path), "w") as f:
        f.write(text)

sheet = Image.new("L", (11 * 32, 64 + 5 * 18), 40)
for i, d in enumerate(digits):
    sheet.paste(d.convert("L"), (i * 32, 0))
for i, l in enumerate(letters):
    sheet.paste(l.convert("L"), ((i % 24) * 14, 68 + (i // 24) * 18))
sheet.resize((sheet.width * 3, sheet.height * 3), Image.NEAREST).save(sys.argv[2] if len(sys.argv) > 2 else os.path.join(HERE, "face.png"))
print(len(digits) * DIGIT_W * 8 + len(letters) * LETTER_W * 2, "bytes")
