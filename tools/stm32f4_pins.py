"""Writes what registry/mcu/stm32f4 says about pins, from the pin data that ST publishes.

    git clone --depth 1 https://github.com/STMicroelectronics/STM32_open_pin_data DIR
    python3 -I tools/stm32f4_pins.py DIR            # or --check: only says whether anything would change

ST's data are under the BSD 3-clause licence, whose text and notice go to registry/mcu/stm32f4/NOTICE.
What comes out: the lines between `// pins of NAME` and `// end of pins` in package.nhl, fw/af_f4.h with
the numbers of the alternate functions for the drivers, and soc/pads_f405.h with all of them for the
model. Only functions that the package has a driver for are offered. Which kind of input and output a pin
has, ST's data do not say: it stands below and comes from the datasheet.
"""

import pathlib
import re
import sys
import xml.etree.ElementTree as ET

PACKAGE = pathlib.Path(__file__).resolve().parent.parent / "registry/mcu/stm32f4"
PART, MCU, GPIO = "Stm32f405rg", "STM32F405RGTx", "GPIO-STM32F417_gpio_v1_0"

# DS8626 Rev 12, table 7, column "I/O structure": FT are tolerant of 5 V, TTa are not. The pulls of PA10 and
# PB12 are stronger (table 48). PC13 to PC15 are FT behind the power switch: 3 mA, and never a source.
CELLS = {
    "ft": "PA0 PA1 PA2 PA3 PA6 PA7 PA8 PA9 PA11 PA12 PA13 PA14 PA15 PB0 PB1 PB2 PB3 PB4 PB5 PB6 PB7 PB8 PB9 PB10 "
    "PB11 PB13 PB14 PB15 PC0 PC1 PC2 PC3 PC4 PC5 PC6 PC7 PC8 PC9 PC10 PC11 PC12 PD2 PH0 PH1",
    "id": "PA10 PB12",
    "tt": "PA4 PA5",
    "slow": "PC13 PC14 PC15",
}
CELL = {pin: cell for cell, pins in CELLS.items() for pin in pins.split()}
# Programming and debugging go through PA13 and PA14; the level of PB2 at a reset is BOOT1.
KEPT = ["PA13", "PA14", "PB2"]
# Signals that the model knows; all others are named in its complaints.
KNOWN = {
    "TIM": r"CH[1-4]N?|ETR|BKIN",
    "USART": "TX|RX|CTS|RTS",
    "UART": "TX|RX",
    "SPI": "SCK|MISO|MOSI|NSS",
    "I2C": "SCL|SDA|SMBA",
    "CAN": "TX|RX",
    "OTG_FS": "DM|DP|ID",
    "SYS": "JTMS_SWDIO|JTCK_SWCLK|JTDI|JTDO_SWO|JTRST",
}


def local(tag):
    return tag.split("}")[-1]


def pin_name(text):
    m = re.match(r"P[A-K]\d+", text)
    return m[0] if m else text


def split(signal):
    """The block and which of its signals"""
    m = re.match(r"(OTG_[FH]S)_(.*)", signal)
    return (m[1], m[2]) if m else tuple(signal.partition("_")[::2])


def order(pin):
    return pin[1], int(pin[2:])


def read_pins(path):
    out = []
    for p in ET.parse(path).getroot():
        if local(p.tag) == "Pin":
            signals = {s.get("Name").removeprefix("USB_") for s in p if local(s.tag) == "Signal"} - {"GPIO"}
            out.append((int(p.get("Position")), pin_name(p.get("Name")), signals))
    return sorted(out)


def read_functions(path):
    """{(pin, signal): number}, TIM2_CH1_ETR being two signals"""
    out = {}
    for p in ET.parse(path).getroot():
        if local(p.tag) != "GPIO_Pin":
            continue
        for s in (s for s in p if local(s.tag) == "PinSignal"):
            numbers = {int(m[1]) for v in s.iter() if (m := re.match(r"GPIO_AF(\d+)_", v.text or ""))}
            assert len(numbers) <= 1, (p.get("Name"), s.get("Name"), numbers)
            both = re.fullmatch(r"(TIM\d+)_CH1_ETR", s.get("Name"))
            for name in [f"{both[1]}_CH1", f"{both[1]}_ETR"] if both else [s.get("Name").removeprefix("USB_")]:
                for number in numbers:
                    out[pin_name(p.get("Name")), re.sub(r"\W", "_", name)] = number
    return out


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
        elif name.startswith("VCAP"):
            kind = "passive"
        elif name == "BOOT0":
            kind = "input cell boot"
        elif name == "NRST":
            kind = "bidir cell reset"
        else:
            kind = f"bidir cell {CELL[name]}"
        lines.append(f"pin {pad} {shown} {kind}")
    odd = {n for n in names if re.match(r"P[A-K]\d", n)} ^ set(CELL)
    assert not odd, f"the table of cells and ST's data differ in {sorted(odd)}"

    # The slow ones carry too little for the signals of a bus.
    free = {n: s if CELL[n] != "slow" else set() for _, n, s in pins if n in CELL and n not in KEPT}

    def worth(n):
        kinds = r"(ADC\d_IN|DAC_OUT|OTG_FS_D|CAN\d|SPI\d|I2C\d_S(DA|CL)|US?ART\d_[RT]X|TIM\d+_CH)"
        return sum(1 for s in free[n] if re.match(kinds, s))

    def on(signal):
        """Pins with the signal, those that carry the fewest others first."""
        found = [n for n, s in free.items() if signal in s]
        assert all((n, signal) in functions for n in found), signal
        return sorted(found, key=lambda n: (worth(n), order(n)))

    lines.append("function uart tx rx {")
    for unit in ("USART1", "USART2", "USART3", "UART4", "UART5", "USART6"):
        lines.append(f"    map {unit} {{ tx {' '.join(on(unit + '_TX'))}; rx {' '.join(on(unit + '_RX'))} }}")
    lines += ["}", "function half data {"]
    for unit in ("USART1", "USART2", "USART3", "UART4", "UART5", "USART6"):
        lines.append(f"    map {unit} {{ data {' '.join(on(unit + '_TX'))} }}")
    lines += ["}", "function spi sck mosi miso cs {"]
    for unit in ("SPI1", "SPI2", "SPI3"):
        ways = "; ".join(f"{role} {' '.join(on(f'{unit}_{role.upper()}'))}" for role in ("sck", "mosi", "miso"))
        lines.append(f"    map {unit} {{ {ways}; cs any }}")
    lines += ["}", "function i2c sda scl {"]
    for unit in ("I2C1", "I2C2", "I2C3"):
        lines.append(f"    map {unit} {{ sda {' '.join(on(unit + '_SDA'))}; scl {' '.join(on(unit + '_SCL'))} }}")
    lines += ["}", "function can tx rx {"]
    for unit in ("CAN1", "CAN2"):
        lines.append(f"    map {unit} {{ tx {' '.join(on(unit + '_TX'))}; rx {' '.join(on(unit + '_RX'))} }}")
    lines += ["}", "function usbfs dp dm {"]
    lines.append(f"    map OTG_FS {{ dp {' '.join(on('OTG_FS_DP'))}; dm {' '.join(on('OTG_FS_DM'))} }}")
    lines += ["}", "function pwm out {"]
    for timer in (1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14):
        for channel in range(1, 5):
            for n, attribute in (("", ""), ("N", "; attr complementary 1")):
                if ways := on(f"TIM{timer}_CH{channel}{n}"):
                    lines.append(f"    map TIM{timer} channel {channel} {{ out {' '.join(ways)}{attribute} }}")
    # hal_motor.c says why TIM8 is not among them.
    roles = {"uh": "CH1", "ul": "CH1N", "vh": "CH2", "vl": "CH2N", "wh": "CH3", "wl": "CH3N"}
    ways = "; ".join(f"{role} {' '.join(on('TIM1_' + signal))}" for role, signal in roles.items())
    lines += ["}", f"function bridge {' '.join(roles)} {{", f"    map TIM1 {{ {ways} }}", "}", "function encoder a b {"]
    for timer in (1, 2, 3, 4, 5, 8):
        a, b = on(f"TIM{timer}_CH1"), on(f"TIM{timer}_CH2")
        lines.append(f"    map TIM{timer} {{ a {' '.join(a)}; b {' '.join(b)} }}")
    lines += ["}", "function adc in {"]
    for n in sorted(free, key=order):
        # All inputs of this package are on ADC1.
        if inputs := [m[1] for s in free[n] if (m := re.fullmatch(r"ADC1_IN(\d+)", s))]:
            lines.append(f"    map {n} ADC1 channel {inputs[0]}")
    lines += ["}", "function dac out {"]
    for channel in (1, 2):
        lines += [f"    map {n} DAC channel {channel}" for n, s in free.items() if f"DAC_OUT{channel}" in s]
    lines.append("}")
    ranked = sorted(free, key=lambda n: (worth(n), order(n)))
    slow = [n for n in ranked if CELL[n] == "slow"]
    fast = [n for n in ranked if CELL[n] != "slow"]
    for kind, some, more in (("out", fast, ""), ("in", slow + fast, "; attr line-by-number 1")):
        lines += [f"function {kind} pin {{", f"    map {{ pin {' '.join(some)}{more} }}", "}"]
    return "".join(f"    {line}\n" for line in lines)


def header(functions):
    lines = [
        "/* af_f4.h - which alternate function brings a signal to a pin.",
        " *",
        " * Written by tools/stm32f4_pins.py from the pin data of STMicroelectronics, see NOTICE. */",
        "#ifndef AF_F4_H",
        "#define AF_F4_H",
        "",
    ]
    for (pin, signal), number in sorted(functions.items(), key=lambda x: (x[0][1], order(x[0][0]))):
        if re.fullmatch(r"(US?ART|CAN)\d_[TR]X|I2C\d_S(DA|CL)|SPI\d_(SCK|MOSI|MISO)|OTG_FS_D[PM]|TIM\d+_(CH\dN?|BKIN)", signal):
            lines.append(f"#define HAL_AF_{signal}_{pin} {number}")
    return "\n".join(lines + ["", "#endif", ""])


def pads(functions, licence):
    lines = [
        "/* Which signal each alternate function brings to a pad of the STM32F405, for its model.",
        " * Made by tools/stm32f4_pins.py from GPIO-STM32F417_gpio_v1_0_Modes.xml in",
        " * https://github.com/STMicroelectronics/STM32_open_pin_data",
        " *",
        *[f" * {line}".rstrip() for line in licence.strip().splitlines()],
        " */",
        "/* clang-format off */",
    ]
    for (pin, signal), number in sorted(functions.items(), key=lambda x: (order(x[0][0]), x[1], x[0][1])):
        block, rest = split(signal)
        known = KNOWN.get(re.sub(r"\d+$", "", block))
        if known and re.fullmatch(known, rest):
            lines.append(f"PAD_AF({pin}, {number}, {block}, {rest})")
        else:
            lines.append(f"PAD_OTHER({pin}, {number}, {signal})")
    return "\n".join(lines + ["/* clang-format on */", ""])


def main():
    arguments = [a for a in sys.argv[1:] if a != "--check"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    data = pathlib.Path(arguments[0])
    functions, pins = read_functions(data / f"mcu/IP/{GPIO}_Modes.xml"), read_pins(data / f"mcu/{MCU}.xml")
    licence = (data / "LICENSE").read_text().replace("\r", "")
    text = (PACKAGE / "package.nhl").read_text()
    begin, end = f"    // pins of {PART}: written by tools/stm32f4_pins.py\n", "    // end of pins\n"
    assert text.count(begin) == 1, f"package.nhl has no line {begin!r}"
    start = text.index(begin) + len(begin)
    files = {
        "package.nhl": text[:start] + package_text(pins, functions) + text[text.index(end, start) :],
        "fw/af_f4.h": header(functions),
        "soc/pads_f405.h": pads(functions, licence),
        "NOTICE": "The pins and alternate functions in package.nhl, fw/af_f4.h and soc/pads_f405.h were taken by\n"
        "tools/stm32f4_pins.py from https://github.com/STMicroelectronics/STM32_open_pin_data, which is under\n"
        "this licence:\n\n" + licence,
    }
    changed = [n for n, t in files.items() if not (PACKAGE / n).exists() or (PACKAGE / n).read_text() != t]
    if "--check" in sys.argv:
        sys.exit(f"would change: {', '.join(changed)}" if changed else 0)
    for name in changed:
        (PACKAGE / name).write_text(files[name])
        print(name)


main()
