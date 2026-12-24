"""Writes what registry/mcu/stm32 says about pins, from the pin data that ST publishes.

    git clone --depth 1 https://github.com/STMicroelectronics/STM32_open_pin_data DIR
    python3 -I tools/stm32_pins.py DIR            # or --check: only says whether anything would change

ST's data are under the BSD 3-clause licence, whose text and notice go to registry/mcu/stm32/NOTICE.
What comes out: the lines between `// pins of NAME` and `// end of pins` in package.nhl, and the
headers fw/af_*.h with the numbers of the alternate functions, for the drivers, and soc/pads_*.h, for the
models. What ST's data do not say, which kind
of input and output a pin has, stands below and comes from the datasheets.
"""

import pathlib
import re
import sys
import xml.etree.ElementTree as ET

PACKAGE = pathlib.Path(__file__).resolve().parent.parent / "registry/mcu/stm32"


class Chip:
    def __init__(self, part, mcu, gpio, family, cells, boot=None):
        self.part, self.mcu, self.gpio, self.family, self.cells, self.boot = part, mcu, gpio, family, cells, boot


def cells(**kinds):
    return {pin: kind for kind, pins in kinds.items() for pin in pins.split()}


# Column "I/O structure" of the pin tables. ft: 5 V tolerant (FT, FT_a, FT_f, FT_u and what else
# begins with FT, without FT_c), tt: not tolerant (TT_a), cc: FT_c, slow: FT behind the power
# switch, which carries 3 mA and must not source any (PC13 to PC15).
CHIPS = [
    # DS12589 Rev 6, table 12, column LQFP48
    Chip(
        "Stm32g431cb",
        "STM32G431C(6-8-B)Tx",
        "GPIO-STM32G43x_gpio_v1_0",
        "g4",
        cells(
            ft="PF0 PF1 PB3 PB5 PB7 PB8 PB9 PB11 PB12 PB15 PA8 PA9 PA10 PA11 PA12 PA13 PA14 PA15",
            tt="PA0 PA1 PA2 PA3 PA4 PA5 PA6 PA7 PB0 PB1 PB2 PB10 PB13 PB14",
            cc="PB4 PB6",
            slow="PC13 PC14 PC15",
            reset="PG10",
        ),
        boot="PB8",
    ),
    # DS12288 Rev 6, table 12, column LQFP64
    Chip(
        "Stm32g474rb",
        "STM32G474R(B-C-E)Tx",
        "GPIO-STM32G47x_gpio_v1_0",
        "g4",
        cells(
            ft="PF0 PF1 PC0 PC2 PC4 PC6 PC7 PC8 PC9 PC10 PC11 PC12 PD2 PA2 PA8 PA9 PA10 PA11 PA12 PA13 PA14 PA15 "
            "PB3 PB5 PB7 PB8 PB9",
            tt="PC1 PC3 PC5 PA0 PA1 PA3 PA4 PA5 PA6 PA7 PB0 PB1 PB2 PB10 PB11 PB12 PB13 PB14 PB15",
            cc="PB4 PB6",
            slow="PC13 PC14 PC15",
            reset="PG10",
        ),
        boot="PB8",
    ),
    # DS12992 Rev 4, table 12, column UFQFPN28
    Chip(
        "Stm32g031g8",
        "STM32G031G(4-6-8)Ux",
        "GPIO-STM32G03x_gpio_v1_0",
        "g0",
        cells(
            ft="PA0 PA1 PA2 PA3 PA4 PA5 PA6 PA7 PA8 PA11 PA12 PA13 PA14 PA15 PB0 PB1 PB3 PB4 PB5 PB6 PB7 PB8 PC6",
            slow="PC14 PC15",
            reset="PF2",
        ),
    ),
]

# Programming and debugging go through these two.
DEBUG = ["PA13", "PA14"]


def local(tag):
    return tag.split("}")[-1]


def pin_name(text):
    """`PC14-OSC32_IN (PC14)` and `PA11 [PA9]` are PC14 and PA11, `PF2 - NRST` is PF2."""
    m = re.match(r"P[A-K]\d+", text)
    return m[0] if m else text.split("/")[0]


def port_order(pin):
    return (pin[1], int(pin[2:]))


def read_pins(path):
    """[(pad, name, signals)] in the order of the pads."""
    out = []
    for p in ET.parse(path).getroot():
        if local(p.tag) != "Pin" or p.get("Variant"):
            continue  # a variant is another pin of the die on the same pad, after a remapping
        signals = {s.get("Name") for s in p if local(s.tag) == "Signal"} - {"GPIO"}
        out.append((p.get("Position"), pin_name(p.get("Name")), signals))
    return sorted(out, key=lambda x: int(x[0]))


def read_functions(path):
    """{(pin, signal): number}"""
    out = {}
    for p in ET.parse(path).getroot():
        if local(p.tag) != "GPIO_Pin":
            continue
        for s in p:
            if local(s.tag) != "PinSignal":
                continue
            for value in s.iter():
                m = re.match(r"GPIO_AF(\d+)_", value.text or "") if local(value.tag) == "PossibleValue" else None
                if m:
                    number = int(m[1])
                    key = (pin_name(p.get("Name")), s.get("Name"))
                    if out.setdefault(key, number) != number:
                        out[key] = min(out[key], number)
    return out


def package_text(chip, pins, functions):
    lines = []
    count = {}
    for _, name, _ in pins:
        count[name] = count.get(name, 0) + 1
    for pad, name, _ in pins:
        name = name.replace("+", "")
        many = count.get(name, 1) > 1
        shown = f"{name}_{pad}" if many else name
        if name.startswith("VSS"):
            lines.append(f"pin {pad} {shown} ground")
        elif name in ("VDD", "VDDA"):
            lines.append(f"pin {pad} {shown} power-in cell supply")
        elif name == "VBAT":
            lines.append(f"pin {pad} {shown} power-in cell battery")
        elif name == "VREF":
            lines.append(f"pin {pad} {shown} power-in cell reference")
        else:
            lines.append(f"pin {pad} {shown} bidir cell {chip.cells[name]}")
    named = {n for _, n, _ in pins}
    odd = {n for n in named if re.match(r"P[A-K]\d", n)} ^ set(chip.cells)
    assert not odd, f"{chip.part}: the table of cells and ST's data differ in {sorted(odd)}"

    kept = [n for n, c in chip.cells.items() if c == "reset"] + DEBUG + ([chip.boot] if chip.boot else [])
    # The slow ones carry too little for the signals of a timer or a bus.
    free = {n: s if chip.cells[n] != "slow" else set() for _, n, s in pins if n in chip.cells and n not in kept}

    def on(signal):
        """Pins with the signal, those that carry the fewest others first."""
        found = [n for n, s in free.items() if signal in s]
        for n in found:
            assert (n, signal) in functions, (chip.part, n, signal)
        return sorted(found, key=lambda n: (worth(n), port_order(n)))

    def on_analog(signal):
        """The same for signals that have no number of an alternate function."""
        return sorted((n for n, s in free.items() if signal in s), key=port_order)

    def worth(n):
        kinds = r"(ADC\d_IN|DAC\d_OUT|OPAMP\d_V|USB_D|FDCAN\d|SPI\d|I2C\d|(LP)?US?ART\d_[RT]X|TIM\d+_CH)"
        return sum(1 for s in free[n] if re.match(kinds, s))

    def units(pattern):
        names = {m[1] for s in free.values() for x in s if (m := re.match(pattern, x))}
        return sorted(names, key=lambda u: (re.sub(r"\d", "", u), int(re.sub(r"\D", "", u.replace("I2C", "I")))))

    def block(kind, roles, maps):
        lines.append(f"function {kind} {' '.join(roles)} {{")
        lines.extend("    " + m for m in maps)
        lines.append("}")

    def together(kind, pattern, roles, fixed="", among=lambda names: names, first=()):
        maps = []
        for unit in sorted(among(units(pattern)), key=lambda u: u not in first):
            ways = {role: on(f"{unit}_{signal}") for role, signal in roles.items()}
            if all(ways.values()):
                inside = "; ".join(f"{role} {' '.join(p)}" for role, p in ways.items())
                maps.append(f"map {unit} {{ {inside}{fixed} }}")
        if maps:
            block(kind, list(roles) + re.findall(r"; (\w+)", fixed), maps)

    together("i2c", r"(I2C\d)_", {"sda": "SDA", "scl": "SCL"})
    together("uart", r"((?:LP)?US?ART\d)_", {"tx": "TX", "rx": "RX"})
    # The wire is that of the transmitter, which also listens.
    together("half", r"((?:LP)?US?ART\d)_", {"data": "TX"})
    # The program moves the select line itself, so it may be any pin.
    together("spi", r"(SPI\d)_", {"sck": "SCK", "mosi": "MOSI", "miso": "MISO"}, "; cs any")
    together("can", r"(FDCAN\d)_", {"tx": "TX", "rx": "RX"})
    pair = [n for signal in ("USB_DP", "USB_DM") for n in on_analog(signal)]
    if pair:
        block("usbfs", ["dp", "dm"], [f"map {' '.join(pair)} USB"])
    # Timers with three complementary outputs, a dead time and a break.
    phases = {f"{phase}{side}": f"CH{i}{n}" for i, phase in enumerate("uvw", 1) for side, n in (("h", ""), ("l", "N"))}
    together("bridge", r"(TIM[18])_CH", phases)
    # TIM2 and TIM5 first: they count to 2^32, the others to 65536.
    together("encoder", r"(TIM[123458])_CH", {"a": "CH1", "b": "CH2"}, first=["TIM2", "TIM5"])

    maps = []
    for unit in units(r"(TIM\d+)_CH"):
        for channel in range(1, 5):
            for n, attr in (("", ""), ("N", "; attr complementary 1")):
                ways = on(f"{unit}_CH{channel}{n}")
                if ways:
                    maps.append(f"map {unit} channel {channel} {{ out {' '.join(ways)}{attr} }}")
    block("pwm", ["out"], maps)

    switches = {f"{phase}{side}": f"CH{k}{n}" for k, phase in enumerate("uvw", 1) for side, n in (("h", ""), ("l", "N"))}
    together("bridge", r"(TIM\d+)_CH", switches)
    # Timers that cannot serve a motor come first.
    advanced = {u for u in units(r"(TIM\d+)_CH") if on(f"{u}_CH3N")}
    counting = {"TIM1", "TIM2", "TIM3", "TIM4", "TIM5", "TIM8"}  # RM0440 table 278, RM0444 table 86
    together(
        "encoder",
        r"(TIM\d+)_CH",
        {"a": "CH1", "b": "CH2"},
        among=lambda names: sorted((n for n in names if n in counting), key=lambda n: n in advanced),
    )

    maps = []
    for n in sorted(free, key=port_order):
        # A pin that two converters reach is given to the first; its channel may differ there.
        inputs = sorted(m.groups() for s in free[n] if (m := re.fullmatch(r"(ADC\d)_IN(\d+)", s)))
        if inputs:
            maps.append(f"map {n} {inputs[0][0]} channel {inputs[0][1]}")
    block("adc", ["in"], maps)
    maps = []
    for unit in units(r"(DAC\d)_OUT"):
        for channel in (1, 2):
            maps.extend(f"map {n} {unit} channel {channel}" for n in on_analog(f"{unit}_OUT{channel}"))
    if maps:
        block("dac", ["out"], maps)

    order = sorted(free, key=lambda n: (worth(n), port_order(n)))
    slow = [n for n in order if chip.cells[n] == "slow"]
    fast = [n for n in order if chip.cells[n] != "slow"]
    block("out", ["pin"], [f"map {{ pin {' '.join(fast)} }}"])
    block("in", ["pin"], [f"map {{ pin {' '.join(slow + fast)} }}"])
    return "".join(f"    {line}\n" for line in lines)


def header(family, tables):
    """Numbers of the alternate functions that the chips of a family have in common."""
    out = {}
    for functions in tables:
        for key, number in functions.items():
            assert out.setdefault(key, number) == number, f"{family}: chips differ in {key}"
    lines = [
        f"/* af_{family}.h - which alternate function brings a signal to a pin.",
        " *",
        " * Written by tools/stm32_pins.py from the pin data of STMicroelectronics, see NOTICE. */",
        f"#ifndef AF_{family.upper()}_H",
        f"#define AF_{family.upper()}_H",
        "",
    ]
    wanted = r"(TIM\d+_(CH\d+N?|ETR|BKIN2?|BK2?)|(LP)?US?ART\d_\w+|I2C\d_\w+|SPI\d_\w+|FDCAN\d_\w+|MCO|RCC_MCO)$"
    for (pin, signal), number in sorted(out.items(), key=lambda x: (x[0][1], port_order(x[0][0]))):
        if re.match(wanted, signal):
            lines.append(f"#define HAL_AF_{signal}_{pin} {number}")
    return "\n".join(lines + ["", "#endif", ""])


# Blocks of which the models know no signal
OTHERS = {"FMC", "HRTIM1", "QUADSPI1"}


def below(element, tag):
    return [e for e in element.iter() if local(e.tag) == tag]


def pads(name, path, licence):
    """All alternate functions of all pads of a chip, for its model."""
    rows = set()
    for pin in below(ET.parse(path).getroot(), "GPIO_Pin"):
        pad = re.match(r"P([A-G])(\d+)", pin.get("Name"))
        for signal in below(pin, "PinSignal") if pad else []:
            for value in below(signal, "PossibleValue"):
                number = re.match(r"GPIO_AF(\d+)_", value.text or "")
                if number:
                    rows.add((pad[1], int(pad[2]), int(number[1]), signal.get("Name")))
    lines = [
        f"/* Which signal of which block each alternate function brings to a pad of the {name}.",
        " * Made from GPIO-*_gpio_v1_0_Modes.xml in https://github.com/STMicroelectronics/STM32_open_pin_data",
        " *",
        *[f" * {line}".rstrip() for line in licence.strip().splitlines()],
        " */",
        "/* clang-format off */",
    ]
    for port, bit, number, signal in sorted(rows):
        block, _, rest = signal.partition("_")
        if block == "IR":
            block, rest = "SYS", signal
        elif not rest or signal == "EVENTOUT":
            block, rest = "SYS", signal
        macro = "PAD_OTHER" if block in OTHERS else "PAD_AF"
        lines.append(f"{macro}(P{port}{bit}, {number}, {block}, {re.sub(r'[^A-Za-z0-9_]', '_', rest)})")
    return "\n".join(lines + ["/* clang-format on */", ""])


def main():
    arguments = [a for a in sys.argv[1:] if a != "--check"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    data = pathlib.Path(arguments[0]) / "mcu"
    text = (PACKAGE / "package.nhl").read_text()
    files, families = {}, {}
    for chip in CHIPS:
        functions = read_functions(data / f"IP/{chip.gpio}_Modes.xml")
        pins = read_pins(data / f"{chip.mcu}.xml")
        families.setdefault(chip.family, []).append(functions)
        begin, end = f"    // pins of {chip.part}: written by tools/stm32_pins.py\n", "    // end of pins\n"
        assert text.count(begin) == 1, f"package.nhl has no line {begin!r}"
        start = text.index(begin) + len(begin)
        text = text[:start] + package_text(chip, pins, functions) + text[text.index(end, start) :]
    files[PACKAGE / "package.nhl"] = text
    for family, tables in families.items():
        files[PACKAGE / f"fw/af_{family}.h"] = header(family, tables)
    licence = (data.parent / "LICENSE").read_text().replace("\r", "")
    for name, gpio in {"g431": "GPIO-STM32G43x_gpio_v1_0", "g474": "GPIO-STM32G47x_gpio_v1_0"}.items():
        files[PACKAGE / f"soc/pads_{name}.h"] = pads(f"STM32{name.upper()}", data / f"IP/{gpio}_Modes.xml", licence)
    files[PACKAGE / "NOTICE"] = (
        "The pins and alternate functions in package.nhl and fw/af_*.h were taken by tools/stm32_pins.py from\n"
        "https://github.com/STMicroelectronics/STM32_open_pin_data, which is under this licence:\n\n" + licence
    )
    changed = [p for p, t in files.items() if not p.exists() or p.read_text() != t]
    if "--check" in sys.argv:
        sys.exit(f"would change: {', '.join(p.name for p in changed)}" if changed else 0)
    for p in changed:
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(files[p])
        print(p.relative_to(PACKAGE.parent.parent.parent))


main()
