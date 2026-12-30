"""Writes what registry/mcu/stm32f103 says about pins, from the pin data that ST publishes.

    git clone --depth 1 https://github.com/STMicroelectronics/STM32_open_pin_data DIR
    python3 -I tools/stm32f103_pins.py DIR          # or --check: only says whether anything would change

ST's data are under the BSD 3-clause licence, whose text and notice go to registry/mcu/stm32f103/NOTICE.
What comes out: the lines between `// pins of NAME` and `// end of pins` in package.nhl, and soc/pads_f103.h
for the model. This chip has no alternate functions by number: a field of AFIO_MAPR moves the signals of a
block together, which `remap` says in package.nhl. Only functions that the package has a driver for are
offered. Which kind of input and output a pin has, ST's data do not say: it stands below and comes from the
datasheet.
"""

import pathlib
import re
import sys
import xml.etree.ElementTree as ET

PACKAGE = pathlib.Path(__file__).resolve().parent.parent / "registry/mcu/stm32f103"
PART, MCU, GPIO = "Stm32f103c8", "STM32F103C(8-B)Tx", "GPIO-STM32F103x8_gpio_v1_0"

# DS5319 Rev 20, table 5, column "I/O level": FT are tolerant of 5 V. PC13 to PC15 stand behind the power
# switch: 3 mA, and never a source.
CELLS = {
    "ft": "PA8 PA9 PA10 PA11 PA12 PA13 PA14 PA15 PB2 PB3 PB4 PB6 PB7 PB8 PB9 PB10 PB11 PB12 PB13 PB14 PB15",
    "io": "PA0 PA1 PA2 PA3 PA4 PA5 PA6 PA7 PB0 PB1 PB5 PD0 PD1",
    "slow": "PC13 PC14 PC15",
}
CELL = {pin: cell for cell, pins in CELLS.items() for pin in pins.split()}
# Programming and debugging go through PA13 and PA14; the level of PB2 at a reset is BOOT1.
KEPT = ["PA13", "PA14", "PB2"]
# Signals that the model knows; all others are named in its complaints.
KNOWN = {
    "TIM": r"CH[1-4]N?|ETR|BKIN",
    "USART": "TX|RX|CTS|RTS",
    "SPI": "SCK|MISO|MOSI|NSS",
    "I2C": "SCL|SDA|SMBA",
    "CAN": "TX|RX",
}
# RM0008 Rev 9, 8.4.2, SWJ_CFG: these belong to the debug port and not to AFIO_MAPR's other fields; the model has
# them in soc/gpio.c.
DEBUG = r"SYS_(JT|SW).*"
# ES096 Rev 15, 2.3.7 and 2.3.8: a clock for I2C1 takes PB5 from any other output, for its SMBA. `remap` keeps
# them apart, for two functions agree on what both name.
SMBA = "I2C1_SMBA"


def local(tag):
    return tag.split("}")[-1]


def pin_name(text):
    m = re.match(r"P[A-E]\d+", text)
    return m[0] if m else text


def order(pin):
    return pin[1], int(pin[2:])


def read_pins(path):
    out = []
    for p in ET.parse(path).getroot():
        if local(p.tag) == "Pin":
            signals = {s.get("Name") for s in p if local(s.tag) == "Signal"} - {"GPIO"}
            out.append((int(p.get("Position")), pin_name(p.get("Name")), signals))
    return sorted(out)


def read_functions(path, pins):
    """{(pin, signal, field of AFIO_MAPR or ALWAYS): values of it with which the signal is there}"""
    out = {}
    for p in ET.parse(path).getroot():
        if local(p.tag) != "GPIO_Pin":
            continue
        for s in (s for s in p if local(s.tag) == "PinSignal"):
            signal, where = re.sub(r"\W", "_", s.get("Name")), pin_name(p.get("Name"))
            for block in (b.get("Name") for b in s if local(b.tag) == "RemapBlock"):
                field, value = re.fullmatch(r"(\w+)_REMAP(\d)", block).groups()
                out.setdefault((where, signal, field), []).append(int(value))
    # Blocks without a field stand only in the list of the pins.
    moved = {signal.partition("_")[0] for (_, signal, _) in out}
    for _, where, signals in pins:
        for signal in signals:
            block = signal.partition("_")[0]
            if block not in moved and (signal == "RCC_MCO" or re.sub(r"\d+$", "", block) in KNOWN):
                out[where, signal, "ALWAYS"] = [0]
    return {key: sorted(values) for key, values in out.items()}


def package_text(pins, functions):
    lines = []
    names = [name for _, name, _ in pins]
    for pad, name, _ in pins:
        shown = f"{name}_{pad}" if names.count(name) > 1 else name
        if name in ("VSS", "VSSA"):
            kind = "ground"
        elif name in ("VDD", "VDDA"):
            kind = "power-in cell supply"
        elif name == "VBAT":
            kind = "power-in cell battery"
        elif name == "BOOT0":
            kind = "input cell boot"
        elif name == "NRST":
            kind = "bidir cell reset"
        else:
            kind = f"bidir cell {CELL[name]}"
        lines.append(f"pin {pad} {shown} {kind}")
    odd = {n for n in names if re.match(r"P[A-E]\d", n)} ^ set(CELL)
    assert not odd, f"the table of cells and ST's data differ in {sorted(odd)}"

    # The slow ones carry too little for the signals of a bus.
    free = {n: s if CELL[n] != "slow" else set() for _, n, s in pins if n in CELL and n not in KEPT}

    def worth(n):
        kinds = r"(ADC\d_IN|SPI\d|I2C\d_S(DA|CL)|USART\d_[RT]X|TIM\d+_CH)"
        mapped = {s for (pin, s, _) in functions if pin == n}
        return sum(1 for s in mapped | free[n] if re.match(kinds, s))

    def ways(block, signals, role_names):
        """Per value of the block's field: a pin for each signal, if this package has them all."""
        fields = {f for (_, s, f) in functions if s in {f"{block}_{x}" for x in signals}}
        assert len(fields) == 1, (block, fields)
        field = fields.pop()
        values = sorted({v for (_, s, f), vs in functions.items() if f == field and s.startswith(block) for v in vs})
        for value in values:
            found = []
            for signal in signals:
                at = [n for n in free if value in functions.get((n, f"{block}_{signal}", field), [])]
                assert len(at) <= 1, (block, signal, value, at)
                found += at
            if len(found) == len(signals):
                fixed = [] if field == "ALWAYS" else [f"remap {block} {value}"]
                # Its clock takes PB5 also if SMBA is not used, but not from an input.
                if block == "I2C1":
                    fixed.append(f"remap {SMBA} 1")
                elif "PB5" in found and role_names[found.index("PB5")] in ("out", "mosi"):
                    fixed.append(f"remap {SMBA} 0")
                roles = "; ".join(f"{role} {pin}" for role, pin in zip(role_names, found))
                yield roles, "".join(f"; {x}" for x in fixed)

    def maps(kind, roles, blocks, signals, more=""):
        lines.append(f"function {kind} {roles} {{")
        for block in blocks:
            for pinned, fixed in ways(block, signals, roles.split()):
                lines.append(f"    map {block} {{ {pinned}{more}{fixed} }}")
        lines.append("}")

    serial, timers = ("USART1", "USART2", "USART3"), ("TIM1", "TIM2", "TIM3")
    # TIM4 is the beat of hal_timer.h.
    maps("uart", "tx rx", serial, ("TX", "RX"))
    maps("half", "data", serial, ("TX",))
    maps("spi", "sck mosi miso cs", ("SPI1", "SPI2"), ("SCK", "MOSI", "MISO"), "; cs any")
    maps("i2c", "sda scl", ("I2C1", "I2C2"), ("SDA", "SCL"))
    lines.append("function pwm out {")
    for timer in timers:
        for channel in range(1, 5):
            for n, attribute in (("", ""), ("N", "; attr complementary 1")):
                if any(s == f"{timer}_CH{channel}{n}" for (_, s, _) in functions):
                    for pinned, fixed in ways(timer, (f"CH{channel}{n}",), ("out",)):
                        lines.append(f"    map {timer} channel {channel} {{ {pinned}{attribute}{fixed} }}")
    lines.append("}")
    maps("encoder", "a b", timers, ("CH1", "CH2"))
    lines.append("function adc in against VDDA {")
    for n in sorted(free, key=order):
        # All inputs of this package are on ADC1.
        if inputs := [m[1] for s in free[n] if (m := re.fullmatch(r"ADC1_IN(\d+)", s))]:
            lines.append(f"    map {n} ADC1 channel {inputs[0]}")
    lines.append("}")
    ranked = sorted(free, key=lambda n: (worth(n), order(n)))
    slow = [n for n in ranked if CELL[n] == "slow"]
    fast = [n for n in ranked if CELL[n] != "slow"]
    for kind, some, more in (("out", fast + slow, ""), ("in", slow + fast, "; attr line-by-number 1")):
        lines += [f"function {kind} pin {{", f"    map {{ pin {' '.join(some)}{more} }}", "}"]
    return "".join(f"    {line}\n" for line in lines)


def pads(functions, licence):
    lines = [
        "/* Which signals the pads of the STM32F103x8 have, and with which value of which field of AFIO_MAPR, for its model.",
        " * Made by tools/stm32f103_pins.py from GPIO-STM32F103x8_gpio_v1_0_Modes.xml and STM32F103C(8-B)Tx.xml in",
        " * https://github.com/STMicroelectronics/STM32_open_pin_data",
        " *",
        *[f" * {line}".rstrip() for line in licence.strip().splitlines()],
        " */",
        "/* clang-format off */",
    ]
    for (pin, signal, field), values in sorted(functions.items(), key=lambda x: (order(x[0][0]), x[0][1])):
        if re.fullmatch(DEBUG, signal):
            continue
        block, _, rest = signal.partition("_")
        known = KNOWN.get(re.sub(r"\d+$", "", block))
        for value in values:
            if known and re.fullmatch(known, rest):
                lines.append(f"PAD_MAP({pin}, {field}, {value}, {block}, {rest})")
            else:
                lines.append(f"PAD_MAP_OTHER({pin}, {field}, {value}, {signal})")
    return "\n".join(lines + ["/* clang-format on */", ""])


def main():
    arguments = [a for a in sys.argv[1:] if a != "--check"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    data = pathlib.Path(arguments[0])
    pins = read_pins(data / f"mcu/{MCU}.xml")
    functions = read_functions(data / f"mcu/IP/{GPIO}_Modes.xml", pins)
    licence = (data / "LICENSE").read_text().replace("\r", "")
    text = (PACKAGE / "package.nhl").read_text()
    begin, end = f"    // pins of {PART}: written by tools/stm32f103_pins.py\n", "    // end of pins\n"
    assert text.count(begin) == 1, f"package.nhl has no line {begin!r}"
    start = text.index(begin) + len(begin)
    files = {
        "package.nhl": text[:start] + package_text(pins, functions) + text[text.index(end, start) :],
        "soc/pads_f103.h": pads(functions, licence),
        "NOTICE": "The pins and their functions in package.nhl and soc/pads_f103.h were taken by\n"
        "tools/stm32f103_pins.py from https://github.com/STMicroelectronics/STM32_open_pin_data, which is under\n"
        "this licence:\n\n" + licence,
    }
    changed = [n for n, t in files.items() if not (PACKAGE / n).exists() or (PACKAGE / n).read_text() != t]
    if "--check" in sys.argv:
        sys.exit(f"would change: {', '.join(changed)}" if changed else 0)
    for name in changed:
        (PACKAGE / name).write_text(files[name])
        print(name)


main()
