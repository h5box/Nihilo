"""Writes what registry/mcu/at32m41x says about pins, from two manuals of Artery that must agree.

    python3 -I tools/at32_pins.py DIR            # or --check: only says whether anything would change

DIR holds the datasheet and the reference manual as https://www.arterychip.com offers them, under the names
below; pdftotext of poppler reads them. The numbers of the functions stand in tables 6-1 to 6-4 of the
reference manual, the pads and what a pad is made of in table 8 of the datasheet. That table names the
functions too, in the same order of pins: where the two differ for one pin nothing is written.

What comes out: the lines between `// pins of NAME` and `// end of pins` in package.nhl, fw/af_at32.h for the
drivers, and soc/pads_at32.h for the model.
"""

import collections
import html
import pathlib
import re
import subprocess
import sys

PACKAGE = pathlib.Path(__file__).resolve().parent.parent / "registry/mcu/at32m41x"
DATASHEET, TABLE_8 = "DS_AT32M412_416_V2.03_EN.pdf", (28, 30)
MANUAL, TABLES_6 = "RM_AT32M412_416_V2.02_EN.pdf", (89, 95)
# The parts, with the column of table 8 that has their pads
PARTS = {"At32m412cb": "lqfp48", "At32m412kb": "qfn32", "At32m416cb": "lqfp48", "At32m416kb": "qfn32"}
COLUMNS = {"qfn32": (72, 95), "lqfp48": (115, 146)}
# Programming and debugging go through PA13 and PA14.
KEPT = ["PA13", "PA14"]
# How the model calls the signals that it knows; all others are named in its complaints.
KNOWN = {
    "TMR": {"EXT": "ETR", "BRK": "BKIN", "BRK2": "BKIN2"}
    | {f"CH{n}": f"CH{n}" for n in range(1, 5)}
    | {f"CH{n}C": f"CH{n}N" for n in range(1, 5)},
    "USART": {"TX": "TX", "RX": "RX", "CTS": "CTS", "RTS_DE": "RTS", "CK": "CK"},
    "SPI": {"SCK": "SCK", "MISO": "MISO", "MOSI": "MOSI", "CS": "NSS"},
    "I2C": {"SCL": "SCL", "SDA": "SDA", "SMBA": "SMBA"},
    "CAN": {"TX": "TX", "RX": "RX", "STB": "STB"},
    "CMP": {"OUT": "OUT"},
}
# Table 21-1 of the reference manual: inputs INP0 to INP2 and INM0 and INM1, output. None: not a pad
AMPLIFIERS = {
    1: (("PA1", "PA3", "PA7"), ("PA3", None), "PA2"),
    2: (("PA7", "PB14", "PB0"), ("PA5", None), "PA6"),
    3: (("PB0", "PB13", "PA1"), ("PB2", "PB10"), "PB1"),
    4: (("PB13", None, "PB11"), ("PB10", None), "PB12"),
}
DEBUG = {"SWDIO": "PA13", "SWCLK": "PA14", "SWO": "PB3"}

Word = collections.namedtuple("Word", "page x y text")


def words(path, pages):
    """Every word with the middle of its box, in points from the upper left corner"""
    first, last = pages
    run = ["pdftotext", "-bbox", "-f", str(first), "-l", str(last), str(path), "-"]
    page, out = first - 1, []
    for line in subprocess.run(run, capture_output=True, text=True, check=True).stdout.splitlines():
        page += "<page" in line
        if m := re.search(r'xMin="([\d.]+)" yMin="([\d.]+)" xMax="([\d.]+)" yMax="([\d.]+)">(.*)</word>', line):
            left, top, right, bottom = (float(m[n]) for n in range(1, 5))
            out.append(Word(page, (left + right) / 2, (top + bottom) / 2, html.unescape(m[5])))
    return out


def read_functions(path):
    """{(pin, number): {signals}}: a word belongs to the nearest pin of its page and the nearest column of the
    head above it, which may stand on a page before."""
    found = words(path, TABLES_6)
    heads = [w for w in found if re.fullmatch(r"MUX\d+", w.text)]
    lines = sorted({(h.page, round(h.y)) for h in heads})
    pins = [w for w in found if re.fullmatch(r"P[ABCF]\d+", w.text) and w.x < 80]
    cells = collections.defaultdict(list)
    for w in found:
        above = [n for n in lines if n < (w.page, w.y - 4)]
        rows = [p for p in pins if p.page == w.page and abs(p.y - w.y) <= 14]
        if w.x < 80 or not above or not rows:
            continue
        head = min((h for h in heads if (h.page, round(h.y)) == above[-1]), key=lambda h: abs(h.x - w.x))
        if abs(head.x - w.x) <= 32:
            cells[min(rows, key=lambda p: abs(p.y - w.y)).text, int(head.text[3:])].append((w.y, w.x, w.text))
    out = {key: set("".join(t for _, _, t in sorted(cell)).split("/")) for key, cell in cells.items()}
    return {key: signals for key, signals in out.items() if signals != {"EVENTOUT"}}


def read_pads(path, functions):
    """[(name, structure, {package: pad}, {analog signals})]"""
    inside = {TABLE_8[0]: (245, 795), TABLE_8[0] + 1: (125, 795), TABLE_8[1]: (125, 680)}
    found = [w for w in words(path, TABLE_8) if inside[w.page][0] < w.y < inside[w.page][1]]
    rows = []
    for number in sorted(w for w in found if 115 < w.x < 145 and re.fullmatch(r"\d+|-|-/49", w.text)):
        near = [w for w in found if w.page == number.page and abs(w.y - number.y) < 4]
        named = [w for w in found if w.page == number.page and abs(w.y - number.y) < 13 and 145 < w.x < 214]
        name = "".join(w.text for w in sorted(named, key=lambda w: (round(w.y / 4), w.x)))
        pads = {}
        for package, (left, right) in COLUMNS.items():
            digits = [w.text for w in near if left < w.x < right and re.fullmatch(r"\d+", w.text)]
            if digits:
                pads[package] = int(digits[0])
        structure = [w.text for w in near if 236 < w.x < 262 and re.fullmatch(r"FT[af]?|TC", w.text)]
        rows.append([name, structure[0] if structure else "", pads, set()])

    def signals(left, right):
        column = sorted((w.page, round(w.y / 3), w.x, w.text) for w in found if left < w.x < right)
        return re.findall(r"[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)*", " ".join(w[3] for w in column).replace("/", " "))

    # The cells follow each other in the order of the pins.
    said = signals(262, 424)
    at = 0
    for row in rows:
        if "EPAD" in row[0] or "V" == row[0][0]:
            row[0] = "VSS" if "SS" in row[0] else "VDD"
            continue
        pin = re.search(r"P[ABCF]\d+", row[0])[0]
        boot, row[0] = "BOOT0" in row[0], pin
        if boot:
            row[1] = "BOOT0"
            continue
        want = sorted(s for (p, _), some in functions.items() if p == pin for s in some)
        here = sorted({w: s for s, w in DEBUG.items()}.get(s, s) for s in said[at : at + len(want)])
        assert here == want, f"{pin}: the datasheet says {here}, the reference manual {want}"
        at += len(want)

    # Inputs of the converters: one at the most in the cell of each pin
    analog = [w for w in found if 424 < w.x < 560]
    for number, row in zip(sorted(w for w in found if 115 < w.x < 145 and re.fullmatch(r"\d+|-|-/49", w.text)), rows):
        mine = [w.text for w in analog if w.page == number.page and abs(w.y - number.y) < 16]
        row[3] = {t for t in mine if re.fullmatch(r"(ADC(1|2|12)_IN\d+|DAC\d_OUT)", t)}
        assert sum(t.startswith("ADC") for t in row[3]) <= 1, row
    return [tuple(r) for r in rows]


def order(pin):
    return pin[1], int(pin[2:])


def signal_table(functions):
    """{(pin, signal): number}. Where a signal can come to a pin in two ways the lower number is taken."""
    out = {}
    for (pin, number), some in sorted(functions.items(), reverse=True):
        for signal in some:
            out[pin, signal] = number
    return out


def cell_of(name, structure):
    if structure == "TC":
        return "slow"
    if name in ("PA13", "PA14", "PB3"):  # note 8 of table 8: with a resistor inside after each reset
        return "pulled"
    return {"FT": "ft", "FTa": "ft", "FTf": "strong", "BOOT0": "boot"}[structure]


def elements(there):
    """What the converters to analog and the amplifiers are in the circuit; soc/dac.c and soc/op.c work the switches."""
    lines = ["model {", "    // Table 48"]
    for n, pad in ((1, "PA4"), (2, "PA5")):
        lines.append(f"    supply dac{n} DAC{n} VSS volts 0V ohms 68kohm")
        lines.append(f"    switch dac{n}-on DAC{n} {pad} ron 1ohm closed 0")
    lines.append("    // Table 50; what the output has inside of its limit of current is an estimate, and so are the leaks")
    for n, (plus, minus, out) in AMPLIFIERS.items():

        def switch(name, a, pad):
            """Where a pad does not come out the model never closes the switch."""
            only = " only amplifiers" if pad in there else ""
            lines.append(f"    switch op{n}-{name} OP{n}{a} {pad if pad in there else 'VSS'} ron 10ohm closed 0{only}")

        lines.append(
            f"    opamp op{n}-amp OP{n}P OP{n}M OP{n}O VDD VSS gain 17800 gbw 8.5MHz slew 8000000 ohms 100ohm "
            "low 0.1V high 0.1V amps 1mA"
        )
        for i in range(3):
            switch(f"p{i}", "P", plus[i])
        lines.append(f"    supply op{n}-dac OP{n}D VSS volts 0V ohms 1kohm")
        lines.append(f"    switch op{n}-pd OP{n}P OP{n}D ron 10ohm closed 0")
        lines.append(f"    resistor op{n}-leak-p OP{n}P VSS ohms 100Mohm")
        for i in range(2):
            switch(f"m{i}", "M", minus[i])
        lines.append(f"    resistor op{n}-leak-m OP{n}M VSS ohms 100Mohm")
        switch("out", "O", out)
        lines.append(f"    resistor op{n}-feedback OP{n}O OP{n}M ohms 1Gohm")
        lines.append(f"    resistor op{n}-foot OP{n}M OP{n}F ohms 1Gohm")
        lines.append(f"    switch op{n}-grounded OP{n}F VSS ron 10ohm closed 0")
        switch("bias", "F", minus[0])
    lines.append("}")
    return lines


def package_text(rows, table, package):
    pins = sorted((pads[package], name, structure, analog) for name, structure, pads, analog in rows if package in pads)
    lines = []
    for pad, name, structure, _ in pins:
        if name in ("VSS", "VDD"):
            twice = sum(1 for p in pins if p[1] == name) > 1
            lines.append(f"pin {pad} {name}{f'_{pad}' * twice} {'ground' if name == 'VSS' else 'power-in cell supply'}")
        elif name == "PF2":
            lines.append(f"pin {pad} NRST bidir cell reset")
        elif structure == "BOOT0":
            lines.append(f"pin {pad} BOOT0 input cell boot")
        else:
            lines.append(f"pin {pad} {name} bidir cell {cell_of(name, structure)}")
    usable = {n: (s, a) for _, n, s, a in pins if re.match(r"P[ABCF]\d", n) and n != "PF2" and s != "BOOT0" and n not in KEPT}
    # The slow ones carry too little for the signals of a bus.
    free = {
        n: {s for p, s in table if p == n} | analog if cell_of(n, structure) != "slow" else set()
        for n, (structure, analog) in usable.items()
    }

    def worth(n):
        kinds = r"(ADC\d+_IN|DAC\d_OUT|CAN1_[RT]X|SPI\d|I2C\d_S(DA|CL)|USART\d_[RT]X|TMR\d+_CH)"
        return sum(1 for s in free[n] if re.match(kinds, s))

    def on(signal):
        """Pins with the signal, those that carry the fewest others first."""
        return sorted((n for n, s in free.items() if signal in s), key=lambda n: (worth(n), order(n)))

    def units(name, count, **roles):
        """A line for each unit all of whose signals come out"""
        lines.append(f"function {name} {' '.join(roles) + (' cs' if name == 'spi' else '')} {{")
        for n in range(1, count + 1):
            unit = {"uart": "USART", "half": "USART"}.get(name, name.upper()) + str(n)
            ways = {role: on(f"{unit}_{signal}") for role, signal in roles.items()}
            if all(ways.values()):
                text = "; ".join(f"{role} {' '.join(some)}" for role, some in ways.items())
                lines.append(f"    map {unit} {{ {text}{'; cs any' if name == 'spi' else ''} }}")
        lines.append("}")

    units("uart", 2, tx="TX", rx="RX")
    units("half", 2, data="TX")
    units("spi", 2, sck="SCK", mosi="MOSI", miso="MISO")
    units("i2c", 2, sda="SDA", scl="SCL")
    units("can", 1, tx="TX", rx="RX")
    lines.append("function pwm out {")
    for timer in (1, 3, 4, 9, 10, 11):
        for channel in range(1, 5):
            for n, attribute in (("", ""), ("C", "; attr complementary 1")):
                if ways := on(f"TMR{timer}_CH{channel}{n}"):
                    lines.append(f"    map TMR{timer} channel {channel} {{ out {' '.join(ways)}{attribute} }}")
    roles = {"uh": "CH1", "ul": "CH1C", "vh": "CH2", "vl": "CH2C", "wh": "CH3", "wl": "CH3C"}
    ways = "; ".join(f"{role} {' '.join(on('TMR1_' + signal))}" for role, signal in roles.items())
    lines += ["}", f"function bridge {' '.join(roles)} {{", f"    map TMR1 {{ {ways} }}", "}", "function encoder a b {"]
    for timer in (1, 3, 4):
        a, b = on(f"TMR{timer}_CH1"), on(f"TMR{timer}_CH2")
        if a and b:
            lines.append(f"    map TMR{timer} {{ a {' '.join(a)}; b {' '.join(b)} }}")
    lines += ["}", "function adc in against VDD {"]
    for n in sorted(free, key=order):
        for s in sorted(free[n]):
            if m := re.fullmatch(r"ADC(1|2|12)_IN(\d+)", s):
                lines.append(f"    map {n} ADC{m[1][0]} channel {m[2]}")
    lines += ["}", "function dac out {"]
    lines += [f"    map {on(f'DAC{channel}_OUT')[0]} DAC channel {channel}" for channel in (1, 2)]
    lines.append("}")
    ranked = sorted(free, key=lambda n: (worth(n), order(n)))
    slow = [n for n in ranked if cell_of(n, usable[n][0]) == "slow"]
    fast = [n for n in ranked if n not in slow]
    for kind, some, more in (("out", fast, ""), ("in", slow + fast, "; attr line-by-number 1")):
        lines += [f"function {kind} pin {{", f"    map {{ pin {' '.join(some)}{more} }}", "}"]
    lines += elements({p[1] for p in pins})
    return "".join(f"    {line}\n" for line in lines)


def header(table):
    lines = [
        "/* af_at32.h - which multiplexed function brings a signal to a pin.",
        " *",
        " * Written by tools/at32_pins.py from tables 6-1 to 6-4 of the reference manual, V2.02. */",
        "#ifndef AF_AT32_H",
        "#define AF_AT32_H",
        "",
    ]
    for (pin, signal), number in sorted(table.items(), key=lambda x: (x[0][1], order(x[0][0]))):
        if re.fullmatch(r"(USART|CAN)\d_[TR]X|I2C\d_S(DA|CL)|SPI\d_(SCK|MOSI|MISO)|TMR\d+_(CH\dC?|BRK2?)", signal):
            lines.append(f"#define HAL_AF_{signal}_{pin} {number}")
    return "\n".join(lines + ["", "#endif", ""])


def pads(functions):
    lines = [
        "/* Which signal each multiplexed function brings to a pad of the AT32M412 and M416, for their model.",
        " * Written by tools/at32_pins.py from tables 6-1 to 6-4 of the reference manual, V2.02. */",
        "/* clang-format off */",
    ]
    for (pin, number), some in sorted(functions.items(), key=lambda x: (order(x[0][0]), x[0][1])):
        for signal in sorted(some):
            block, _, rest = signal.partition("_")
            name = KNOWN.get(re.sub(r"\d+$", "", block), {}).get(rest)
            if signal in DEBUG:
                block, name = "SYS", signal
            lines.append(f"PAD_AF({pin}, {number}, {block}, {name})" if name else f"PAD_OTHER({pin}, {number}, {signal})")
    return "\n".join(lines + ["/* clang-format on */", ""])


def main():
    arguments = [a for a in sys.argv[1:] if a != "--check"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    data = pathlib.Path(arguments[0])
    functions = read_functions(data / MANUAL)
    rows, table = read_pads(data / DATASHEET, functions), signal_table(functions)
    text = (PACKAGE / "package.nhl").read_text()
    for part, package in PARTS.items():
        begin, end = f"    // pins of {part}: written by tools/at32_pins.py\n", "    // end of pins\n"
        assert text.count(begin) == 1, f"package.nhl has no line {begin!r}"
        start = text.index(begin) + len(begin)
        text = text[:start] + package_text(rows, table, package) + text[text.index(end, start) :]
    files = {"package.nhl": text, "fw/af_at32.h": header(table), "soc/pads_at32.h": pads(functions)}
    changed = [n for n, t in files.items() if not (PACKAGE / n).exists() or (PACKAGE / n).read_text() != t]
    if "--check" in sys.argv:
        sys.exit(f"would change: {', '.join(changed)}" if changed else 0)
    for name in changed:
        (PACKAGE / name).write_text(files[name])
        print(name)


main()
