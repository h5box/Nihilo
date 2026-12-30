"""Makes fw/glyphs.c and fw/glyphs.h: the big digits and the Chinese words, as columns for the display.

    python3 tools/glyphs.py wqy-microhei.ttc

The font is WenQuanYi Micro Hei, Apache License 2.0 (package fonts-wqy-microhei of Debian). Needs Pillow.
"""
from PIL import Image, ImageDraw, ImageFont
import sys
FONT = sys.argv[1]
BOLD = 7
def cols(im):
    w, h = im.size
    pages = (h + 7) // 8
    out = []
    for p in range(pages):
        for x in range(w):
            b = 0
            for r in range(8):
                y = p * 8 + r
                if y < h and im.getpixel((x, y)): b |= 1 << r
            out.append(b)
    return out
def digits(size):
    """20 rows high and bolder than the font; drawn 8 times as large and then made smaller."""
    f = ImageFont.truetype(FONT, 8 * size)
    asc = f.getbbox("0", stroke_width=BOLD)
    k = 20 / (asc[3] - asc[1])
    g = {}
    for ch in "0123456789.-C%\u00b0":
        x0, y0, x1, y1 = f.getbbox(ch, stroke_width=BOLD)
        im = Image.new("L", (x1 - x0, y1 - y0), 0)
        ImageDraw.Draw(im).text((-x0, -y0), ch, font=f, fill=255, stroke_width=BOLD)
        w, h = max(1, round((x1 - x0) * k * 0.84)), max(1, round((y1 - y0) * k))
        im = im.resize((w, h), Image.LANCZOS).point(lambda v: 255 if v > 120 else 0)
        ww = 13 if ch.isdigit() else w + 2
        c = Image.new("L", (ww, 24), 0)
        c.paste(im, ((ww - w) // 2, 1 + round((y0 - asc[1]) * k)))
        g[ch] = c
    return g, asc
def han(ch, size, index, height, dy=0, wide=None):
    f = ImageFont.truetype(FONT, size, index=index)
    w = wide or size
    im = Image.new("1", (w, height), 0)
    d = ImageDraw.Draw(im); d.fontmode = "1"
    d.text((0, dy), ch, font=f, fill=1)
    return im
if __name__ == "__main__":
    small = sorted(set("空气好该开窗了快准备中灯灭分不是温湿度坏传感器"))
    ascii_ = "CO2pm0123456789!:"
    ascii_ = "".join(dict.fromkeys(ascii_))
    big = sorted(set("准备中传感器坏了"))
    g, asc = digits(24)
    out = ["/* Made by tools/glyphs.py from WenQuanYi Micro Hei, Apache License 2.0. */", '#include "glyphs.h"', ""]
    def table(name, rows, n):
        out.append(f"const uint8_t {name}[][{n}] = {{")
        for ch, c in rows:
            out.append("    {" + ", ".join(f"0x{b:02x}" for b in c) + "}, /* " + ch + " */")
        out.append("};\n")
    names = {".": "DOT", "-": "MINUS", "C": "C", "%": "PERCENT", "\u00b0": "DEGREE"}
    mx = max(im.size[0] for im in g.values())
    rows = []; widths = []
    for ch, im in g.items():
        c = Image.new("L", (mx, 24), 0); c.paste(im, (0, 0)); rows.append((ch, cols(c))); widths.append(im.size[0])
    out.append("const uint8_t NUM_WIDTH[] = {" + ", ".join(map(str, widths)) + "};")
    table("NUM", rows, mx * 3)
    table("ASCII12", [(ch, cols(han(ch, 12, 1, 12, -1, 6))) for ch in ascii_], 12)
    table("HAN12", [(ch, cols(han(ch, 12, 0, 12, -1))) for ch in small], 24)
    table("HAN24", [(ch, cols(han(ch, 24, 0, 24, -2))) for ch in big], 72)
    open("fw/glyphs.c", "w").write("\n".join(out))
    h = ["/* Made by tools/glyphs.py */", "#ifndef GLYPHS_H", "#define GLYPHS_H", "#include <stdint.h>", f"#define NUM_COLUMNS {mx}",
         "enum { NUM_DOT = 10, NUM_MINUS, NUM_C, NUM_PERCENT, NUM_DEGREE };",
         f'#define ASCII12_CHARS "{ascii_}"', "/* Characters of the words in screen.c, by their place in the tables. */"]
    import unicodedata
    h.append("enum han12 { " + ", ".join(f"S_{ord(c):04X}" for c in small) + " };")
    h.append("enum han24 { " + ", ".join(f"L_{ord(c):04X}" for c in big) + " };")
    h += ["extern const uint8_t NUM_WIDTH[], NUM[][NUM_COLUMNS * 3], ASCII12[][12], HAN12[][24], HAN24[][72];", "#endif", ""]
    open("fw/glyphs.h", "w").write("\n".join(h))
