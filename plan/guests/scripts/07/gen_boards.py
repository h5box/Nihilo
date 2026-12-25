#!/usr/bin/env python3
"""Generator of 25 diverse, sensible Nihilo hardware devices for board & factory-file auditing.

Covers:
- 20 to 150 parts
- 2, 4, and 6 layers (multiple stackups, 35 um and 70 um copper, colors, finishes, thicknesses)
- With and without enclosures (PLA/PETG/ABS, ears, doors, magnets, lid/base text, plungers, OLED, antenna stands-out)
- Fine pitch (0.4 mm QFN/DF40/CM5, 0.5 mm LQFP-48/LQFP-64/QFN-40/USB-C/SHT40/BME280/LSM6DSV16X)
- Large contacts (XT30, XT60, Screw2, Screw2Wide, RJ45, Shunt2m, BSC014N06NS, high current 5A..15A)
- Connectors at the edge (straight, round, and polygon edges; multi-edge placement)
- Bottom-side SMD parts & odd rotations (0/45/90/180/270 deg), mask-margin, custom silkscreen text
- Rectangular, circular, and non-convex L-polygon outlines with circular and slotted cutouts
- Differential pairs (90 ohm), Kelvin sense, and >30 V high-voltage clearances

Apache-2.0
"""

from __future__ import annotations

import argparse
import random
from pathlib import Path

SIMPLE_FW = """\
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_LED, HAL_OUT);
    hal_pin_write(BOARD_LED, 1);
    for (;;) {
        hal_idle();
    }
}
"""

UART_FW = """\
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_LED, HAL_OUT);
    hal_pin_write(BOARD_LED, 1);
    hal_uart_puts(BOARD_SERIAL, "ready\\n");
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c >= 0) {
            char ch = (char)c;
            hal_uart_write(BOARD_SERIAL, &ch, 1);
        } else {
            hal_idle();
        }
    }
}
"""


def write_project(base_dir: Path, name: str, nhl: str, fw: str | None = None) -> None:
    proj = base_dir / name
    (proj / "hw").mkdir(parents=True, exist_ok=True)
    toml_lines = [
        "[device]",
        f'name = "{name}"',
        'version = "0.1.0"',
        'hardware = "hw/main.nhl"',
    ]
    if fw is not None:
        (proj / "fw").mkdir(parents=True, exist_ok=True)
        (proj / "fw" / "main.c").write_text(fw)
        toml_lines.append('firmware = ["fw/main.c"]')
    (proj / "nihilo.toml").write_text("\n".join(toml_lines) + "\n")
    (proj / "hw" / "main.nhl").write_text(nhl)


def usb_power_block(use_usb_c5v: bool = False) -> tuple[list[str], list[str], list[str], list[str]]:
    """Returns (uses, circuit_lines, harness_lines, place_lines)."""
    if not use_usb_c5v:
        uses = ["power/usb-c-3v3", "world/usb-host"]
        circ = [
            "    net VBUS 5V",
            "    net V3V3 3.3V",
            "    net GND ground",
            "    usb: UsbPower",
            "    usb.vbus -- VBUS",
            "    usb.v3v3 -- V3V3",
            "    usb.gnd -- GND",
            "    V3V3 -- rbleed: Res(3.3k) -- GND",
        ]
        harn = [
            "        host: UsbHost",
            "        host.cable -- usb.cable",
        ]
        plc = ["        place usb.j edge bottom"]
        return uses, circ, harn, plc
    else:
        uses = ["block/usb-c-5v", "block/rail-3v3", "world/usb-host"]
        circ = [
            "    net V5 5V",
            "    net V3V3 3.3V",
            "    net GND ground",
            "    usb: UsbC5v",
            "    usb.vout -- V5",
            "    usb.gnd -- GND",
            "    V5 -- r_usb_pg: Res(10k) -- usb.good",
            "    reg3: Rail3v3",
            "    reg3.vin -- V5",
            "    reg3.v3v3 -- V3V3",
            "    reg3.gnd -- GND",
            "    V3V3 -- r_3v3_pg: Res(10k) -- reg3.good",
            "    V3V3 -- rbleed: Res(3.3k) -- GND",
        ]
        harn = [
            "        host: UsbHost",
            "        host.cable -- usb.cable",
        ]
        plc = ["        place usb.j edge bottom"]
        return uses, circ, harn, plc


def power24_block(high_amps: int = 0, with_12v: bool = False, big_plug: str = "Xt30Plug") -> tuple[list[str], list[str], list[str], list[str]]:
    uses = ["connector/amass", "fuse/0451", "diode/tvs-both", "block/input-24v", "block/buck-3a", "block/rail-3v3", "world/bench-supply"]
    a_str = f" amps {high_amps}A" if high_amps > 0 else ""
    circ = [
        f"    net VIN_RAW 24V{a_str}",
        f"    net VIN24 24V{a_str}",
        "    net V24 24V",
        "    net V5 5V amps 2A",
        "    net V3V3 3.3V",
        "    net GND ground",
        f"    pwr_in: {big_plug}",
        "    pwr_in.PLUS -- VIN_RAW -- fin: Fuse0451 -- VIN24",
        "    pwr_in.MINUS -- GND",
        "    VIN24 -- tvs_in: TvsBoth33 -- GND",
        "    in24: Input24",
        "    in24.vin -- VIN24",
        "    in24.gnd -- GND",
        "    in24.vout -- V24",
        "    V3V3 -- r_in24_pg: Res(10k) -- in24.good",
        "    in24.amps -- r_in24_a: Res(10k) -- GND",
        "    buck5: Buck5",
        "    buck5.vin -- V24",
        "    buck5.gnd -- GND",
        "    buck5.vout -- V5",
        "    buck5.enable -- V24",
        "    V5 -- r_b5_pg: Res(10k) -- buck5.good",
        "    reg3: Rail3v3",
        "    reg3.vin -- V5",
        "    reg3.v3v3 -- V3V3",
        "    reg3.gnd -- GND",
        "    V3V3 -- r_3v3_pg: Res(10k) -- reg3.good",
    ]
    if with_12v:
        circ += [
            "    net V12 12V amps 2A",
            "    buck12: Buck12",
            "    buck12.vin -- V24",
            "    buck12.gnd -- GND",
            "    buck12.vout -- V12",
            "    buck12.enable -- V24",
            "    V5 -- r_b12_pg: Res(10k) -- buck12.good",
            "    V12 -- r_12_load: Res(2.2k) -- GND",
        ]
    harn = [
        "        sup: BenchSupply",
        "        sup.P -- pwr_in.PLUS",
        "        sup.N -- pwr_in.MINUS",
    ]
    plc = ["        place pwr_in edge left"]
    return uses, circ, harn, plc


def led_bank(prefix: str, count: int, rail: str = "V3V3", rng: random.Random | None = None, bottom_some: bool = False) -> tuple[list[str], list[str], list[str]]:
    colors = ["green", "red"]
    vals = ["1k", "2.2k", "3.3k", "4.7k"]
    circ = []
    plc = []
    for i in range(count):
        col = colors[i % len(colors)] if rng is None else rng.choice(colors)
        rv = vals[i % len(vals)] if rng is None else rng.choice(vals)
        circ.append(f"    {rail} -- {prefix}_r{i}: Res({rv}) -- {prefix}_d{i}: Led({col}) -- GND")
        if bottom_some and i % 3 == 0:
            plc.append(f"        place {prefix}_r{i} bottom")
            plc.append(f"        place {prefix}_d{i} bottom")
    return ["led/indicator"], circ, plc


def divider_bank(prefix: str, count: int, rail: str = "V3V3", rng: random.Random | None = None, bottom_some: bool = False, net_volts: str = "", cap_volts: str = "") -> tuple[list[str], list[str]]:
    rvals = ["4.7k", "10k", "22k", "47k", "100k"]
    cvals = ["10nF", "100nF", "1uF"]
    circ = []
    plc = []
    v_sfx = f" {net_volts}" if net_volts else ""
    cv_sfx = f", volts: {cap_volts}" if cap_volts else ""
    for i in range(count):
        r1 = rvals[i % len(rvals)] if rng is None else rng.choice(rvals)
        r2 = rvals[(i + 2) % len(rvals)] if rng is None else rng.choice(rvals)
        cv = cvals[i % len(cvals)] if rng is None else rng.choice(cvals)
        circ.append(f"    net {prefix}_n{i}{v_sfx}")
        circ.append(f"    {rail} -- {prefix}_ra{i}: Res({r1}) -- {prefix}_n{i} -- {prefix}_rb{i}: Res({r2}) -- GND")
        circ.append(f"    {prefix}_n{i} -- {prefix}_c{i}: Cap({cv}{cv_sfx}) -- GND")
        if bottom_some and i % 2 == 0:
            plc.append(f"        place {prefix}_ra{i} bottom")
            plc.append(f"        place {prefix}_c{i} bottom")
    return circ, plc


def protected_header4(name: str, edge: str, rail: str = "V3V3", with_text: bool = False) -> tuple[list[str], list[str], list[str]]:
    uses = ["connector/header", "diode/esd5z5v0"]
    circ = [
        f"    {name}: Header4",
        f"    {name}.P1 -- GND",
        f"    {rail} -- {name}_r2: Res(4.7k) -- {name}.P2",
        f"    {rail} -- {name}_r3: Res(4.7k) -- {name}.P3",
        f"    {name}.P2 -- {name}_d2: Esd5z5v0 -- GND",
        f"    {name}.P3 -- {name}_d3: Esd5z5v0 -- GND",
        f"    {name}.P4 -- GND",
    ]
    plc = [
        f"        place {name} edge {edge}",
        f"        place {name}_d2 near {name}.P2 within 8mm",
        f"        place {name}_d3 near {name}.P3 within 8mm",
    ]
    if with_text:
        plc += [
            f'        text "GND" near {name}.P1',
            f'        text "S1" near {name}.P2',
            f'        text "S2" near {name}.P3',
        ]
    return uses, circ, plc


def protected_gh4(name: str, edge: str, rail: str = "V3V3") -> tuple[list[str], list[str], list[str]]:
    uses = ["connector/jst-gh", "diode/esd5z5v0"]
    circ = [
        f"    {name}: Gh4",
        f"    {name}.P1 -- GND",
        f"    {rail} -- {name}_r2: Res(4.7k) -- {name}.P2",
        f"    {rail} -- {name}_r3: Res(4.7k) -- {name}.P3",
        f"    {name}.P2 -- {name}_d2: Esd5z5v0 -- GND",
        f"    {name}.P3 -- {name}_d3: Esd5z5v0 -- GND",
        f"    {name}.P4 -- GND",
    ]
    plc = [
        f"        place {name} edge {edge}",
        f"        place {name}_d2 near {name}.P2 within 8mm",
        f"        place {name}_d3 near {name}.P3 within 8mm",
    ]
    return uses, circ, plc


def i2c_peripherals(mcu_bus: str, kinds: list[str], bottom_set: set[str] | None = None) -> tuple[list[str], list[str], list[str]]:
    bottom_set = bottom_set or set()
    uses: list[str] = []
    circ: list[str] = []
    plc: list[str] = []
    for k in kinds:
        if k == "sht40":
            uses.append("sensor/sht40")
            circ += [
                "    sht: Sht40",
                "    sht.VDD -- V3V3",
                "    sht.VSS -- GND",
                f"    {mcu_bus} -- sht.i2c",
            ]
            if k in bottom_set:
                plc.append("        place sht bottom")
        elif k == "bme280":
            uses.append("sensor/bme280")
            circ += [
                "    bme: Bme280",
                "    bme.VDD -- V3V3",
                "    bme.VDDIO -- V3V3",
                "    bme.GND -- GND",
                "    bme.GND2 -- GND",
                "    bme.CSB -- V3V3",
                "    bme.SDO -- GND",
                f"    {mcu_bus} -- bme.i2c",
            ]
            if k in bottom_set:
                plc.append("        place bme bottom")
        elif k == "tmp117":
            uses.append("sensor/tmp117")
            circ += [
                "    tmp: Tmp117",
                "    tmp.VDD -- V3V3",
                "    tmp.GND -- GND",
                "    tmp.ADD0 -- GND",
                "    V3V3 -- r_tmp_al: Res(10k) -- tmp.ALERT",
                f"    {mcu_bus} -- tmp.i2c",
            ]
            if k in bottom_set:
                plc.append("        place tmp bottom")
        elif k == "veml":
            uses.append("sensor/veml7700")
            circ += [
                "    lux: Veml7700",
                "    lux.VDD -- V3V3",
                "    lux.GND -- GND",
                f"    {mcu_bus} -- lux.i2c",
            ]
            if k in bottom_set:
                plc.append("        place lux bottom")
        elif k == "eeprom":
            uses.append("memory/i2c-memory")
            circ += [
                "    eep: At24c256c",
                "    eep.VCC -- V3V3",
                "    eep.GND -- GND",
                "    eep.A0 -- GND",
                "    eep.A1 -- GND",
                "    eep.A2 -- GND",
                "    eep.WP -- GND",
                f"    {mcu_bus} -- eep.i2c",
            ]
            if k in bottom_set:
                plc.append("        place eep bottom")
        elif k == "tca9555":
            uses.append("logic/expander")
            circ += [
                "    exp1: Tca9555",
                "    exp1.VCC -- V3V3",
                "    exp1.GND -- GND",
                "    exp1.A0 -- GND",
                "    exp1.A1 -- GND",
                "    exp1.A2 -- GND",
                f"    {mcu_bus} -- exp1.i2c",
            ]
            if k in bottom_set:
                plc.append("        place exp1 bottom")
        elif k == "pca9685":
            uses.append("logic/servo-pwm")
            circ += [
                "    pwm1: Pca9685",
                "    pwm1.VDD -- V3V3",
                "    pwm1.VSS -- GND",
                "    pwm1.A0 -- GND",
                "    pwm1.A1 -- GND",
                "    pwm1.A2 -- GND",
                "    pwm1.A3 -- GND",
                "    pwm1.A4 -- GND",
                "    pwm1.A5 -- GND",
                "    pwm1.OE -- GND",
                "    pwm1.EXTCLK -- GND",
                f"    {mcu_bus} -- pwm1.i2c",
            ]
            if k in bottom_set:
                plc.append("        place pwm1 bottom")
        elif k == "oled":
            uses.append("display/oled-096")
            circ += [
                "    oled: Oled096",
                "    oled.VCC -- V3V3",
                "    oled.GND -- GND",
                f"    {mcu_bus} -- oled.i2c",
            ]
        elif k == "imu":
            uses.append("imu/lsm6dsv16x")
            circ += [
                "    imu: Lsm6dsv16x",
                "    imu.Vdd -- V3V3",
                "    imu.Vdd_IO -- V3V3",
                "    imu.GND -- GND",
                '    imu."SDx/AH1/Qvar1" -- GND',
                '    imu."SCx/AH2/Qvar2" -- GND',
                '    imu."SDO/SA0" -- GND',
                "    imu.CS -- V3V3",
                f"    {mcu_bus} -- imu.i2c",
            ]
            if k in bottom_set:
                plc.append("        place imu bottom")
    return uses, circ, plc


def shift_chain(name: str, count: int, bottom_half: bool = False) -> tuple[list[str], list[str], list[str]]:
    uses = ["logic/shift-register", "led/indicator"]
    circ = [
        f"    net {name}_clk",
        f"    net {name}_lat",
        f"    net {name}_dat",
        f"    V3V3 -- {name}_rclk: Res(10k) -- {name}_clk",
        f"    V3V3 -- {name}_rlat: Res(10k) -- {name}_lat",
        f"    V3V3 -- {name}_rdat: Res(10k) -- {name}_dat",
    ]
    plc = []
    prev = f"{name}_dat"
    for i in range(count):
        u = f"{name}_sr{i}"
        circ += [
            f"    {u}: ShiftOut595",
            f"    {u}.VCC -- V3V3",
            f"    {u}.GND -- GND",
            f"    {u}.MR -- V3V3",
            f"    {u}.OE -- GND",
            f"    {u}.SHCP -- {name}_clk",
            f"    {u}.STCP -- {name}_lat",
            f"    {u}.DS -- {prev}",
            f"    {u}.Q0 -- {u}_r0: Res(1k) -- {u}_d0: Led(green) -- GND",
            f"    {u}.Q1 -- {u}_r1: Res(1k) -- {u}_d1: Led(red) -- GND",
        ]
        prev = f"{u}.Q7S"
        if bottom_half and i % 2 == 1:
            plc.append(f"        place {u} bottom")
    return uses, circ, plc


def mcu_ch32() -> tuple[list[str], list[str]]:
    return ["mcu/ch32v003", "led/indicator"], [
        "    mcu: Ch32v003",
        "    mcu.VDD -- V3V3",
        "    mcu.VSS -- GND",
        "    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND",
    ]


def mcu_stm32g431(with_xtal: bool = False) -> tuple[list[str], list[str]]:
    uses = ["mcu/stm32", "led/indicator"]
    decl = "    mcu: Stm32g431cb(hse: 8MHz)" if with_xtal else "    mcu: Stm32g431cb"
    circ = [
        decl,
        "    mcu.VDD_24 -- V3V3",
        "    mcu.VDD_36 -- V3V3",
        "    mcu.VDD_48 -- V3V3",
        "    mcu.VDDA -- V3V3",
        "    mcu.VREF -- V3V3",
        "    mcu.VBAT -- V3V3",
        "    mcu.VSS_23 -- GND",
        "    mcu.VSS_35 -- GND",
        "    mcu.VSS_47 -- GND",
        "    mcu.VSSA -- GND",
        "    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND",
    ]
    if with_xtal:
        uses.append("crystal/smd3225")
        circ += [
            "    y: Crystal8M",
            "    y.X1 -- mcu.PF0",
            "    y.X2 -- mcu.PF1",
            "    y.CASE -- GND",
            "    y.X1 -- cy1: Cap(15pF) -- GND",
            "    y.X2 -- cy2: Cap(15pF) -- GND",
        ]
    return uses, circ


def mcu_stm32g474(with_xtal: bool = False) -> tuple[list[str], list[str]]:
    uses = ["mcu/stm32", "led/indicator"]
    decl = "    mcu: Stm32g474rb(hse: 8MHz)" if with_xtal else "    mcu: Stm32g474rb"
    circ = [
        decl,
        "    mcu.VDD_16 -- V3V3",
        "    mcu.VDD_32 -- V3V3",
        "    mcu.VDD_48 -- V3V3",
        "    mcu.VDD_64 -- V3V3",
        "    mcu.VDDA -- V3V3",
        "    mcu.VREF -- V3V3",
        "    mcu.VBAT -- V3V3",
        "    mcu.VSS_15 -- GND",
        "    mcu.VSS_31 -- GND",
        "    mcu.VSS_47 -- GND",
        "    mcu.VSS_63 -- GND",
        "    mcu.VSSA -- GND",
        "    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND",
    ]
    if with_xtal:
        uses.append("crystal/smd3225")
        circ += [
            "    y: Crystal8M",
            "    y.X1 -- mcu.PF0",
            "    y.X2 -- mcu.PF1",
            "    y.CASE -- GND",
            "    y.X1 -- cy1: Cap(15pF) -- GND",
            "    y.X2 -- cy2: Cap(15pF) -- GND",
        ]
    return uses, circ


def mcu_stm32f405() -> tuple[list[str], list[str]]:
    uses = ["mcu/stm32f4", "crystal/yxc-3225", "led/indicator"]
    circ = [
        "    mcu: Stm32f405rg(hse: 8MHz)",
        "    mcu.VBAT -- V3V3",
        "    mcu.VDD_19 -- V3V3",
        "    mcu.VDD_32 -- V3V3",
        "    mcu.VDD_48 -- V3V3",
        "    mcu.VDD_64 -- V3V3",
        "    mcu.VDDA -- V3V3",
        "    mcu.VSS_18 -- GND",
        "    mcu.VSS_63 -- GND",
        "    mcu.VSSA -- GND",
        "    y: Crystal3225(8MHz)",
        "    y.GND -- GND",
        "    mcu.PH0 -- y.X1",
        "    mcu.PH1 -- y.X2",
        "    y.X1 -- cy1: Cap(15pF) -- GND",
        "    y.X2 -- cy2: Cap(15pF) -- GND",
        "    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND",
    ]
    return uses, circ


def mcu_esp32c3() -> tuple[list[str], list[str]]:
    uses = ["mcu/esp32c3", "led/indicator"]
    circ = [
        "    mcu: Esp32c3Mini1",
        '    mcu."3V3" -- V3V3',
        "    mcu.GND -- GND",
        "    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND",
    ]
    return uses, circ


def assemble_nhl(
    dev_name: str,
    brief: str,
    uses: list[str],
    circ: list[str],
    harness: list[str],
    board_lines: list[str],
    enclosure: str | None = None,
    limits: str | None = None,
    scenario: str = "",
) -> str:
    dedup_uses = []
    for u in ["passive"] + uses:
        if u not in dedup_uses:
            dedup_uses.append(u)
    parts = [f"use {u}" for u in dedup_uses]
    parts.append("")
    parts.append(f"device {dev_name} {{")
    parts.append(f'    brief "{brief}"')
    parts.append("")
    parts.extend(circ)
    parts.append("")
    if harness:
        parts.append("    harness {")
        parts.extend(harness)
        parts.append("    }")
        parts.append("")
    parts.append("    board {")
    parts.extend(board_lines)
    parts.append("    }")
    if enclosure:
        parts.append("")
        parts.append(f"    {enclosure}")
    if limits:
        parts.append("")
        parts.append(f"    {limits}")
    parts.append("}")
    if scenario:
        parts.append("")
        parts.append(scenario)
    return "\n".join(parts) + "\n"


def scenario_usb(has_led: bool = True, ms: int = 320) -> str:
    ms = max(ms, 320)
    lines = [
        f"scenario wakes for {ms}ms {{",
        "    expect volts V3V3 3.1V..3.5V from 260ms",
    ]
    if has_led:
        lines.append("    expect volts led 2.4V..3.5V from 290ms")
    lines.append("}")
    return "\n".join(lines)


def scenario_24v(has_led: bool = True, ms: int = 40) -> str:
    lines = [
        f"scenario wakes for {ms}ms {{",
        "    set sup.volts 24V",
        "    expect volts V5 4.7V..5.3V from 25ms",
        "    expect volts V3V3 3.1V..3.5V from 25ms",
    ]
    if has_led:
        lines.append("    expect volts led 2.4V..3.5V from 32ms")
    lines.append("}")
    return "\n".join(lines)


def generate_all(out_dir: Path, seed: int = 707) -> list[str]:
    rng = random.Random(seed)
    names: list[str] = []

    # ------------------------------------------------------------------
    # 01: 2L green HASL, small ~22 parts, CH32V003 + SHT40 + Button + PLA enclosure w/ ears & lid text
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40"])
    nhl = assemble_nhl(
        "B01SmallEnc", "2L compact ~22-part sensor node with PLA enclosure, ears, and lid text",
        u + um + ui + ["switch/ts1187a"],
        c + cm + ci + [
            "    mcu.in(btn) -- sw: Button -- GND",
            "    V3V3 -- r_btn: Res(10k) -- mcu.in(btn)",
        ],
        h,
        [
            "        size 50mm x 36mm",
            "        corner 2.5mm",
            '        screws "M2.5" inset 3.5mm',
            "        layers 2",
            "        color green",
            "        finish hasl",
            "        place sw at 10mm 25mm",
        ] + p + pi,
        enclosure='enclosure { wall 2mm; gap 0.5mm; below 3mm; above 1mm; corner 3mm; material "PLA"; ears 3.5mm left right; text "N01" at 32mm 16mm size 5mm }',
        limits="limits { quantity 20; ambient 0C..45C }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b01_2l_small_enc", nhl, SIMPLE_FW)
    names.append("b01_2l_small_enc")

    # ------------------------------------------------------------------
    # 02: 2L green HASL, ~35 parts, bottom-side SMD parts + asymmetric ICs on bottom rotated 0/90/180/270
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "tmp117", "eeprom"], bottom_set={"tmp117", "eeprom"})
    ul, cl, pl = led_bank("ind", 4, rng=rng, bottom_some=True)
    cd, pd = divider_bank("div", 3, rng=rng, bottom_some=True)
    uh, ch, ph = protected_gh4("j_ext", "top")
    nhl = assemble_nhl(
        "B02BotParts", "2L double-sided SMD board testing bottom CPL, rotation, mask, and silkscreen",
        u + um + ui + ul + uh,
        c + cm + ci + cl + cd + ch,
        h,
        [
            "        size 56mm x 42mm",
            "        corner 2mm",
            '        screws "M2.5" inset 3.5mm',
            "        layers 2",
            "        place tmp at 18mm 22mm rot 90deg",
            "        place eep at 36mm 22mm rot 180deg",
            "        place ind_d0 at 14mm 32mm rot 270deg",
            '        text "BOT" near eep',
        ] + p + pi + pl + pd + ph,
        limits="limits { quantity 10 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b02_2l_bot_parts", nhl, SIMPLE_FW)
    names.append("b02_2l_bot_parts")

    # ------------------------------------------------------------------
    # 03: 2L BLACK ENIG, ~40 parts, fine-pitch I2C sensor array (tests 0.13mm black mask web!)
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tmp117", "veml", "eeprom", "imu"])
    uh, ch, ph = protected_header4("j_bus", "right")
    nhl = assemble_nhl(
        "B03BlackEnig", "2L black ENIG fine-pitch multi-sensor board",
        u + um + ui + uh,
        c + cm + ci + ch,
        h,
        [
            "        size 62mm x 46mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 2",
            "        color black",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
        ] + p + pi + ph,
        limits="limits { quantity 15 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b03_2l_black_enig", nhl, SIMPLE_FW)
    names.append("b03_2l_black_enig")

    # ------------------------------------------------------------------
    # 04: 2L WHITE, 70 um copper, leaded-hasl, high current 5A, XT30 + Screw2 + MOSFET + fuse
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=5, big_plug="Xt30Plug")
    ul, cl, pl = led_bank("st", 4)
    nhl = assemble_nhl(
        "B04White70um", "2L white 70um heavy-copper 5A power board with XT30 and screw terminals",
        u + ul + ["connector/screw-terminal", "transistor/mosfet"],
        c + cl + [
            "    net LOAD_OUT amps 5A volts 24V",
            "    out_term: Screw2",
            "    out_term.P1 -- VIN24",
            "    out_term.P2 -- LOAD_OUT",
            "    q_sw: Bsc014n06ns",
            "    q_sw.D -- LOAD_OUT",
            "    q_sw.S -- GND",
            "    V5 -- r_gate: Res(10k) -- q_sw.G",
            "    q_sw.G -- r_gpd: Res(100k) -- GND",
            "    V24 -- r_bleed24: Res(10k) -- GND",
        ],
        h,
        [
            "        size 74mm x 56mm",
            "        corner 2mm",
            '        screws "M3" inset 4mm',
            "        layers 2",
            "        copper 70um",
            "        color white",
            "        finish leaded-hasl",
            "        rules { track 0.2mm; power-track 0.5mm; clearance 0.2mm; via 0.6mm drill 0.3mm }",
            "        place out_term edge right",
        ] + p + pl,
        limits="limits { quantity 10 }",
        scenario=scenario_24v(False, 35),
    )
    write_project(out_dir, "b04_2l_white_70um", nhl, None)
    names.append("b04_2l_white_70um")

    # ------------------------------------------------------------------
    # 05: 2L ROUND board (circle 68mm) with circular center cutout + slot cutout + edge connectors on circle!
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "tmp117"])
    uh, ch, ph = protected_gh4("j_top", "top")
    ul, cl, pl = led_bank("ring", 5)
    nhl = assemble_nhl(
        "B05RoundCutout", "2L circular board with central bore and slot cutout",
        u + um + ui + uh + ul,
        c + cm + ci + ch + cl,
        h,
        [
            "        circle 68mm",
            '        screws "M3" circle 60mm count 4 from 45deg',
            "        cutout circle 14mm",
            "        cutout 10mm x 3mm at 34mm 52mm corner 1.5mm rot 0deg",
            "        layers 2",
            "        color green",
        ] + p + pi + ph + pl,
        limits="limits { quantity 5 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b05_2l_round_cutout", nhl, SIMPLE_FW)
    names.append("b05_2l_round_cutout")

    # ------------------------------------------------------------------
    # 06: 2L NON-CONVEX L-SHAPED POLYGON outline with inward rounded corner & slot cutout
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "eeprom", "tca9555"])
    uh1, ch1, ph1 = protected_header4("j_left", "left")
    uh2, ch2, ph2 = protected_gh4("j_right", "right")
    cd, pd = divider_bank("an", 4, rng=rng)
    nhl = assemble_nhl(
        "B06PolyLShape", "2L non-convex L-shaped polygon board with inward corner",
        u + um + ui + uh1 + uh2,
        c + cm + ci + ch1 + ch2 + cd,
        h,
        [
            "        outline {",
            "            at 0mm 0mm corner 3mm",
            "            at 76mm 0mm corner 3mm",
            "            at 76mm 36mm corner 3mm",
            "            at 42mm 36mm corner 3mm",
            "            at 42mm 68mm corner 3mm",
            "            at 0mm 68mm corner 3mm",
            "        }",
            '        hole "M3" at 5mm 5mm',
            '        hole "M3" at 71mm 5mm',
            '        hole "M3" at 5mm 63mm',
            '        hole "M3" at 37mm 63mm',
            "        cutout 8mm x 2.5mm at 20mm 34mm corner 1mm",
            "        layers 2",
            "        place usb.j edge bottom at 22mm",
            "        place j_left edge left at 46mm",
            "        place j_right edge right at 18mm",
        ] + pi + [x for x in ph1 if "edge" not in x] + [x for x in ph2 if "edge" not in x] + pd,
        limits="limits { quantity 5 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b06_2l_poly_lshape", nhl, SIMPLE_FW)
    names.append("b06_2l_poly_lshape")

    # ------------------------------------------------------------------
    # 07: 2L HIGH VOLTAGE (>30V: 36V net, IPC-2221 spacing & .kicad_dru export!)
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    ul, cl, pl = led_bank("hv", 3)
    cd, pd = divider_bank("mon", 4, net_volts="volts 3.3V", cap_volts="16V")
    nhl = assemble_nhl(
        "B07HighVolt", "2L board with 36V high-voltage section testing IPC-2221 clearances and .kicad_dru",
        u + ul + ["connector/screw-terminal", "diode/tvs-both"],
        c + cl + cd + [
            "    net HV36 36V",
            "    net HV_SENSE volts 5V",
            "    j_hv: Screw2Wide",
            "    j_hv.P1 -- HV36",
            "    j_hv.P2 -- GND",
            "    HV36 -- tvs_hv: TvsBoth40 -- GND",
            "    HV36 -- r_hv1: Res(100k) -- r_hv2: Res(100k) -- HV_SENSE -- r_hv3: Res(10k) -- GND",
            "    HV_SENSE -- c_hv: Cap(100nF, volts: 16V) -- GND",
        ],
        h + [
            "        hv_sup: Adapter(36V, 1A)",
            "        hv_sup.P -- j_hv.P1",
            "        hv_sup.N -- j_hv.P2",
        ],
        [
            "        size 68mm x 48mm",
            "        corner 2mm",
            '        screws "M3" inset 4mm',
            "        layers 2",
            "        place j_hv edge right",
            '        text "36V MAX" near j_hv.P1',
        ] + p + pl + pd,
        limits="limits { quantity 5 }",
        scenario=(
            "scenario wakes for 320ms {\n"
            "    expect volts V3V3 3.1V..3.5V from 260ms\n"
            "    expect volts HV_SENSE 1.5V..2.0V from 260ms\n"
            "}"
        ),
    )
    nhl = "use world/adapter\n" + nhl
    write_project(out_dir, "b07_2l_highvolt", nhl, None)
    names.append("b07_2l_highvolt")

    # ------------------------------------------------------------------
    # 08: 2L mask-margin 0.04mm, custom rotated text, non-90deg part rotations (45deg)
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "tmp117"])
    ul, cl, pl = led_bank("rot", 4)
    nhl = assemble_nhl(
        "B08MaskMargin", "2L board with mask-margin 0.04mm, 45deg rotated parts, and multi-angle text",
        u + um + ui + ul,
        c + cm + ci + cl,
        h,
        [
            "        size 58mm x 46mm",
            "        corner 2mm",
            '        screws "M2.5" inset 3.5mm',
            "        layers 2",
            "        rules { track 0.2mm; clearance 0.2mm; mask-margin 0.04mm }",
            "        place rot_d0 at 14mm 32mm rot 45deg",
            "        place rot_d1 at 22mm 32mm rot 135deg",
            "        place rot_d2 at 30mm 32mm rot 225deg",
            "        place rot_d3 bottom",
            "        place rot_d3 at 38mm 32mm rot 45deg",
            '        text "REV A" at 12mm 16mm rot 90deg',
            '        text "3.3V" at 46mm 38mm rot 180deg',
        ] + p + pi + pl,
        limits="limits { quantity 5 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b08_2l_mask_margin", nhl, SIMPLE_FW)
    names.append("b08_2l_mask_margin")

    # ------------------------------------------------------------------
    # 09: 2L complex ENCLOSURE with door, magnets, ears, text on base & lid, 2 buttons (plungers), OLED, buzzer
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "oled"])
    uh, ch, ph = protected_header4("j_ser", "right")
    nhl = assemble_nhl(
        "B09EncFull", "2L board with full-featured enclosure: door, magnets, ears, 2 plungers, OLED, buzzer",
        u + um + ui + uh + ["switch/ts1187a", "sounder/mlt8530"],
        c + cm + ci + ch + [
            "    mcu.in(b1) -- sw1: Button -- GND",
            "    V3V3 -- rb1: Res(10k) -- mcu.in(b1)",
            "    mcu.in(b2) -- sw2: Button -- GND",
            "    V3V3 -- rb2: Res(10k) -- mcu.in(b2)",
            "    buz: Buzzer",
            "    buz.vcc -- V3V3",
            "    buz.gnd -- GND",
            "    mcu.pwm(tone) -- buz.drive",
        ],
        h,
        [
            "        size 68mm x 50mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 2",
            "        place usb.j edge bottom at 34mm",
            "        place oled at 34mm 32mm",
            "        place sw1 at 14mm 14mm",
            "        place sw2 at 54mm 14mm",
        ] + pi + ph,
        enclosure=(
            'enclosure { wall 2mm; gap 0.5mm; below 10mm; above 1.2mm; corner 3mm; material "PETG"; '
            'ears 4mm left right; '
            'magnet 8mm x 2mm at 14mm 38mm 54mm 38mm; '
            'door 28mm x 14mm at 34mm 25mm; '
            'text "PANEL" at 34mm 8mm size 5mm }'
        ),
        limits="limits { quantity 10; ambient 0C..50C }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b09_2l_enc_door_mag", nhl, SIMPLE_FW)
    names.append("b09_2l_enc_door_mag")

    # ------------------------------------------------------------------
    # 10: 2L BLUE, 1.2mm thickness, HASL, JST XH + GH + Screw2 edge connectors
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(False)
    um, cm = mcu_ch32()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["bme280", "veml"])
    uh1, ch1, ph1 = protected_gh4("j_gh", "left")
    ul, cl, pl = led_bank("b10", 3)
    nhl = assemble_nhl(
        "B10BlueThin", "2L blue 1.2mm thin board with mixed edge connectors",
        u + um + ui + uh1 + ul + ["connector/jst-xh", "diode/esd5z5v0"],
        c + cm + ci + ch1 + cl + [
            "    j_xh: Xh3",
            "    j_xh.P1 -- GND",
            "    V3V3 -- r_xh2: Res(4.7k) -- j_xh.P2",
            "    j_xh.P2 -- d_xh2: Esd5z5v0 -- GND",
            "    j_xh.P3 -- GND",
        ],
        h,
        [
            "        size 54mm x 40mm",
            "        corner 2mm",
            '        screws "M2" inset 3mm',
            "        layers 2",
            "        thickness 1.2mm",
            "        color blue",
            "        finish hasl",
            "        place j_xh edge right",
            "        place d_xh2 near j_xh.P2 within 8mm",
        ] + p + pi + ph1 + pl,
        limits="limits { quantity 3 }",
        scenario=scenario_usb(True, 40),
    )
    write_project(out_dir, "b10_2l_thin_blue", nhl, SIMPLE_FW)
    names.append("b10_2l_thin_blue")

    # ------------------------------------------------------------------
    # 11: 4L green HASL, ~55 parts, STM32G431CB (LQFP-48 0.5mm pitch) + crystal + SPI Flash + USB 90ohm pair + enclosure
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32g431(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "tmp117", "eeprom"])
    uh, ch, ph = protected_gh4("j_io", "right")
    nhl = assemble_nhl(
        "B11FourStm32g431", "4L STM32G431 LQFP-48 fine-pitch board with SPI flash, USB diff pair, and enclosure",
        u + um + ui + uh + ["memory/spi-flash", "switch/ts1187a"],
        c + cm + ci + ch + [
            "    net USB_DP",
            "    net USB_DM",
            "    usb.data.dp -- USB_DP -- mcu.PA12",
            "    usb.data.dm -- USB_DM -- mcu.PA11",
            "    pair USB_DP USB_DM 90ohm",
            "    fl: W25q64",
            "    fl.VCC -- V3V3",
            "    fl.GND -- GND",
            "    fl.WP -- V3V3",
            "    fl.HOLD -- V3V3",
            "    mcu.spi(mem) -- fl.spi",
            "    V3V3 -- r_fl_cs: Res(10k) -- fl.CS",
            "    mcu.in(key) -- sw: Button -- GND",
            "    V3V3 -- r_key: Res(10k) -- mcu.in(key)",
        ],
        h,
        [
            "        size 64mm x 50mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place usb.j edge bottom at 32mm",
            "        place usb.clamp at 32mm 13mm",
            "        place mcu at 32mm 28mm",
        ] + pi + ph,
        enclosure='enclosure { wall 2mm; gap 0.5mm; below 3mm; above 1mm; corner 3mm; material "PLA" }',
        limits="limits { quantity 10; ambient 0C..50C }",
        scenario=scenario_usb(True, 45),
    )
    write_project(out_dir, "b11_4l_stm32g431", nhl, SIMPLE_FW)
    names.append("b11_4l_stm32g431")

    # ------------------------------------------------------------------
    # 12: 4L ENIG, ~85 parts, STM32G474RB (LQFP-64) + RS485 + CAN FD + TCA9555 + PCA9685 + IMU
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32g474(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tca9555", "pca9685", "eeprom"])
    us, cs, ps = shift_chain("io", 2)
    nhl = assemble_nhl(
        "B12FourStm32g474", "4L ENIG STM32G474 LQFP-64 IO controller with RS485, CAN FD, IMU, and expanders",
        u + um + ui + us + ["block/can-fd", "block/rs485", "imu/lsm6dsv16x", "connector/jst-gh", "connector/header"],
        c + cm + ci + cs + [
            "    imu: Lsm6dsv16x",
            "    imu.Vdd -- V3V3",
            "    imu.Vdd_IO -- V3V3",
            "    imu.GND -- GND",
            '    imu."SDx/AH1/Qvar1" -- GND',
            '    imu."SCx/AH2/Qvar2" -- GND',
            "    mcu.spi(imu_bus) -- imu.spi",
            "    V3V3 -- r_imu_cs: Res(10k) -- imu.CS",
            "    can: CanFdEnd",
            "    can.v5 -- V5",
            "    can.v3v3 -- V3V3",
            "    can.gnd -- GND",
            "    can.silent -- GND",
            "    mcu.can(net) -- can.can",
            "    j_can: Gh4",
            "    j_can.P1 -- can.bus.h",
            "    j_can.P2 -- can.bus.l",
            "    j_can.P3 -- GND",
            "    j_can.P4 -- GND",
            "    rs: Rs485End",
            "    rs.v3v3 -- V3V3",
            "    rs.gnd -- GND",
            "    rs.talk -- GND",
            "    mcu.uart(rs_u) -- rs.line",
            "    j_rs: Gh4",
            "    j_rs.P1 -- rs.bus.a",
            "    j_rs.P2 -- rs.bus.b",
            "    j_rs.P3 -- GND",
            "    j_rs.P4 -- GND",
        ],
        h,
        [
            "        size 80mm x 62mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place j_can edge right",
            "        place j_rs edge left",
        ] + p + pi + ps,
        limits="limits { quantity 10 }",
        scenario=scenario_usb(True, 45),
    )
    write_project(out_dir, "b12_4l_stm32g474", nhl, SIMPLE_FW)
    names.append("b12_4l_stm32g474")

    # ------------------------------------------------------------------
    # 13: 4L 70um heavy copper, LARGE CONTACTS (XT60 + Screw2Wide), 12A high current, Kelvin sense on Shunt2m + INA226 + heatsink
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=12, with_12v=True, big_plug="Xt60Plug")
    ul, cl, pl = led_bank("pwr", 4)
    nhl = assemble_nhl(
        "B13PowerBridge", "4L 70um heavy-copper 12A power distribution with XT60, Kelvin shunt sense, INA226, and heatsink",
        u + ul + ["connector/screw-terminal", "passive/shunt", "monitor/ina226", "transistor/mosfet", "block/valve"],
        c + cl + [
            "    net BUS_SHUNT 24V amps 12A",
            "    net LOAD_A amps 12A volts 24V",
            "    VIN24 -- sh1: Shunt2m -- BUS_SHUNT",
            "    mon: Ina226",
            "    mon.VS -- V3V3",
            "    mon.GND -- GND",
            "    mon.A0 -- GND",
            "    mon.A1 -- GND",
            "    mon.VBUS -- BUS_SHUNT",
            "    mon.IN_P -- VIN24",
            "    mon.IN_N -- BUS_SHUNT",
            "    sense mon.IN_P at sh1.A",
            "    sense mon.IN_N at sh1.B",
            "    V3V3 -- r_mon_sda: Res(4.7k) -- mon.SDA",
            "    V3V3 -- r_mon_scl: Res(4.7k) -- mon.SCL",
            "    V3V3 -- r_mon_al: Res(10k) -- mon.ALERT",
            "    out1: Screw2Wide",
            "    out1.P1 -- BUS_SHUNT",
            "    out1.P2 -- LOAD_A",
            "    q1: Bsc014n06ns",
            "    q1.D -- LOAD_A",
            "    q1.S -- GND",
            "    V5 -- rq1: Res(10k) -- q1.G",
            "    q1.G -- rq1pd: Res(100k) -- GND",
            "    v1: Valve",
            "    v1.vin -- V24",
            "    v1.gnd -- GND",
            "    v1.on -- GND",
            "    j_v1: Screw2",
            "    j_v1.P1 -- v1.plus",
            "    j_v1.P2 -- v1.minus",
        ],
        h,
        [
            "        size 90mm x 66mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        copper 70um",
            "        heatsink bottom 36mm x 26mm at 45mm 33mm 4C/W through 0.5C/W",
            "        rules { track 0.2mm; power-track 0.5mm; clearance 0.2mm; via 0.6mm drill 0.3mm }",
            "        place out1 edge right",
            "        place j_v1 edge top",
            "        place mon near sh1 within 12mm",
        ] + p + pl,
        limits="limits { quantity 10 }",
        scenario=scenario_24v(False, 35),
    )
    write_project(out_dir, "b13_4l_power_bridge", nhl, None)
    names.append("b13_4l_power_bridge")

    # ------------------------------------------------------------------
    # 14: 4L JLC04161H-3313 stackup, FINE PITCH QFN-40 (DRV8323H) + thermal vias + 0.15/0.15/0.45/0.20 fine rules!
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=8, big_plug="Xt30Plug")
    um, cm = mcu_stm32g431(with_xtal=False)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "eeprom"])
    nhl = assemble_nhl(
        "B14QfnFine", "4L JLC04161H-3313 fine-pitch QFN-40 DRV8323H with thermal pad vias and fine rules",
        u + um + ui + ["gate-driver/drv8323", "transistor/mosfet", "passive/shunt", "connector/screw-terminal"],
        c + cm + ci + [
            "    net PH_U amps 5A volts 24V",
            "    net PH_V amps 5A volts 24V",
            "    net SRC_U amps 5A",
            "    drv: Drv8323h",
            "    drv.VM -- V24",
            "    drv.VDRAIN -- V24",
            "    drv.PGND -- GND",
            "    drv.AGND -- GND",
            "    drv.EP -- GND",
            "    drv.VREF -- V3V3",
            "    drv.CPL -- cfly: Cap(47nF, volts: 50V) -- drv.CPH",
            "    drv.VCP -- cvcp: Cap(1uF, volts: 25V) -- V24",
            "    drv.MODE -- GND",
            "    drv.ENABLE -- GND",
            "    drv.CAL -- GND",
            "    drv.VDS -- rvds: Res(22k) -- GND",
            "    V3V3 -- rflt: Res(10k) -- drv.nFAULT",
            "    drv.INHA -- GND",
            "    drv.INLA -- GND",
            "    drv.INHB -- GND",
            "    drv.INLB -- GND",
            "    drv.INHC -- GND",
            "    drv.INLC -- GND",
            "    q_hu: Bsc014n06ns",
            "    q_lu: Bsc014n06ns",
            "    q_hu.D -- V24",
            "    q_hu.G -- drv.GHC",
            "    q_hu.S -- PH_U",
            "    q_lu.D -- PH_U",
            "    drv.SHC -- PH_U",
            "    q_lu.G -- drv.GLC",
            "    q_lu.S -- SRC_U",
            "    SRC_U -- shu: Shunt2m -- GND",
            "    drv.SPC -- SRC_U",
            "    drv.SNC -- GND",
            "    sense drv.SPC at shu.A",
            "    sense drv.SNC at shu.B",
            "    drv.SHA -- PH_V",
            "    drv.SHB -- PH_V",
            "    drv.SPA -- GND",
            "    drv.SNA -- GND",
            "    drv.SPB -- GND",
            "    drv.SNB -- GND",
            "    V24 -- cbr1: Cap(10uF, volts: 50V) -- GND",
            "    j_mot: Screw2",
            "    j_mot.P1 -- PH_U",
            "    j_mot.P2 -- PH_V",
        ],
        h,
        [
            "        size 80mm x 62mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            '        stackup "JLC04161H-3313"',
            "        rules { track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.2mm }",
            "        place j_mot edge right",
        ] + p + pi,
        limits="limits { quantity 5 }",
        scenario=scenario_24v(True, 45),
    )
    write_project(out_dir, "b14_4l_qfn_fine", nhl, SIMPLE_FW)
    names.append("b14_4l_qfn_fine")

    # ------------------------------------------------------------------
    # 15: 4L DOUBLE-SIDED PCBA (~90 parts), asymmetric ICs on BOTTOM at 0, 45, 90, 180, 270 deg!
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32g431(with_xtal=False)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tmp117", "veml", "eeprom", "tca9555", "pca9685"],
                                 bottom_set={"tmp117", "veml", "eeprom", "tca9555"})
    us, cs, ps = shift_chain("ds", 3, bottom_half=True)
    cd, pd = divider_bank("db", 6, rng=rng, bottom_some=True)
    uh1, ch1, ph1 = protected_gh4("j_l", "left")
    uh2, ch2, ph2 = protected_gh4("j_r", "right")
    nhl = assemble_nhl(
        "B15DoubleSided", "4L double-sided populated board with multi-angle bottom ICs",
        u + um + ui + us + uh1 + uh2,
        c + cm + ci + cs + cd + ch1 + ch2,
        h,
        [
            "        size 82mm x 60mm",
            "        corner 2.5mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place tmp at 20mm 44mm rot 90deg",
            "        place eep at 40mm 44mm rot 180deg",
            "        place lux at 60mm 44mm rot 270deg",
            "        place ds_sr1 at 30mm 20mm rot 45deg",
        ] + p + pi + ps + pd + ph1 + ph2,
        limits="limits { quantity 10 }",
        scenario=scenario_usb(True, 45),
    )
    write_project(out_dir, "b15_4l_double_sided", nhl, SIMPLE_FW)
    names.append("b15_4l_double_sided")

    # ------------------------------------------------------------------
    # 16: 4L ESP32-C3-MINI-1 (antenna keepout & stands-out in enclosure!) + OLED + SHT40 + buttons + PETG case
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_esp32c3()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "oled", "eeprom"])
    uh, ch, ph = protected_header4("j_dbg", "right")
    nhl = assemble_nhl(
        "B16Esp32Enc", "4L ESP32-C3-MINI-1 module with antenna keepout and PETG enclosure",
        u + um + ui + uh + ["switch/ts1187a"],
        c + cm + ci + ch + [
            "    mcu.in(btn) -- sw: Button -- GND",
            "    V3V3 -- r_sw: Res(10k) -- mcu.in(btn)",
        ],
        h,
        [
            "        size 64mm x 50mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm; edge 0.3mm }",
            "        place mcu edge top at 32mm",
            "        place usb.j edge bottom at 32mm",
            "        place oled at 24mm 24mm",
        ] + pi + ph,
        enclosure='enclosure { wall 2mm; gap 0.5mm; below 3mm; above 1mm; corner 3mm; material "PETG"; stands-out mcu }',
        limits="limits { quantity 10; ambient 0C..50C }",
        scenario=scenario_usb(True, 60),
    )
    write_project(out_dir, "b16_4l_esp32_enc", nhl, SIMPLE_FW)
    names.append("b16_4l_esp32_enc")

    # ------------------------------------------------------------------
    # 17: 4L ROUND board (circle 78mm), AS5047P auto-centered on bottom, XT30 + 2x GH4 on curved rim, STM32G431
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=6, big_plug="Xt30Plug")
    um, cm = mcu_stm32g431(with_xtal=True)
    nhl = assemble_nhl(
        "B17RoundMotor", "4L circular 78mm encoder & CAN controller with auto-centered bottom AS5047P",
        u + um + ["encoder/magnetic", "block/can-fd", "connector/jst-gh", "switch/msk12c02"],
        c + cm + [
            "    enc: As5047p",
            "    enc.VDD -- V3V3",
            "    enc.VDD3V3 -- V3V3",
            "    enc.GND -- GND",
            "    enc.Test -- GND",
            "    mcu.spi(enc_spi) -- enc.spi",
            "    V3V3 -- r_miso: Res(10k) -- enc.MISO",
            "    can: CanFdEnd",
            "    can.v5 -- V5",
            "    can.v3v3 -- V3V3",
            "    can.gnd -- GND",
            "    can.silent -- GND",
            "    mcu.can(bus) -- can.can",
            "    j_in: Gh4",
            "    j_in.P1 -- can.bus.h",
            "    j_in.P2 -- can.bus.l",
            "    j_in.P3 -- GND",
            "    j_in.P4 -- GND",
            "    j_out: Gh4",
            "    j_out.P1 -- can.bus.h",
            "    j_out.P2 -- can.bus.l",
            "    j_out.P3 -- GND",
            "    j_out.P4 -- GND",
        ],
        h,
        [
            "        circle 78mm",
            '        screws "M3" circle 70mm count 4 from 45deg',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place enc bottom",
            "        place pwr_in edge top",
            "        place j_in edge left",
            "        place j_out edge right",
        ],
        limits="limits { quantity 5 }",
        scenario=scenario_24v(True, 45),
    )
    write_project(out_dir, "b17_4l_round_motor", nhl, SIMPLE_FW)
    names.append("b17_4l_round_motor")

    # ------------------------------------------------------------------
    # 18: 4L Ethernet (W5500 LQFP-48 + RJ45 large THT/NPTH) + MicroSD + STM32F405 (LQFP-64) + USB pair
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32f405()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "eeprom"])
    nhl = assemble_nhl(
        "B18Ethernet", "4L STM32F405 + W5500 Ethernet RJ45 + MicroSD board",
        u + um + ui + ["comms/w5500", "connector/micro-sd"],
        c + cm + ci + [
            "    eth: Ethernet",
            "    eth.v3v3 -- V3V3",
            "    eth.gnd -- GND",
            "    eth.shield -- GND",
            "    mcu.spi(eth_spi) -- eth.spi",
            "    V3V3 -- r_eth_cs: Res(10k) -- eth.spi.cs",
            "    mcu.out(eth_rst) -- eth.reset",
            "    V3V3 -- r_eth_rdy: Res(10k) -- eth.ready",
            "    sd: MicroSd",
            "    sd.VDD -- V3V3",
            "    sd.VSS -- GND",
            "    sd.SHELL -- GND",
            "    V3V3 -- r_sd_cd: Res(10k) -- sd.DETECT",
            "    V3V3 -- r_sd_d1: Res(47k) -- sd.DAT1",
            "    V3V3 -- r_sd_d2: Res(47k) -- sd.DAT2",
            "    V3V3 -- r_sd_cs: Res(47k) -- sd.DAT3",
            "    V3V3 -- r_sd_cmd: Res(47k) -- sd.CMD",
            "    V3V3 -- r_sd_d0: Res(47k) -- sd.DAT0",
            "    sd.CLK -- r_sd_clk: Res(47k) -- GND",
        ],
        h,
        [
            "        size 84mm x 64mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place eth.jack edge right",
            "        place sd edge left",
        ] + p + pi,
        limits="limits { quantity 5 }",
        scenario=scenario_usb(True, 55),
    )
    write_project(out_dir, "b18_4l_ethernet", nhl, SIMPLE_FW)
    names.append("b18_4l_ethernet")

    # ------------------------------------------------------------------
    # 19: 4L DENSE ~120 parts: STM32G474 + 4x ShiftOut595 + 2x TCA9555 + PCA9685 + 3x ThermistorInput + 4 edge connectors + enclosure
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32g474(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tmp117", "eeprom", "tca9555", "pca9685"])
    us, cs, ps = shift_chain("d19", 4)
    uh1, ch1, ph1 = protected_header4("j_a", "left")
    uh2, ch2, ph2 = protected_header4("j_b", "right")
    uh3, ch3, ph3 = protected_gh4("j_c", "top")
    cd, pd = divider_bank("m19", 6, rng=rng)
    ul, cl, pl = led_bank("l19", 6, rng=rng)
    nhl = assemble_nhl(
        "B19Dense120", "4L dense ~120-part industrial IO board with enclosure",
        u + um + ui + us + uh1 + uh2 + uh3 + ul + ["block/thermistor", "switch/ts1187a"],
        c + cm + ci + cs + ch1 + ch2 + ch3 + cd + cl + [
            "    th0: ThermistorInput",
            "    th0.v3v3 -- V3V3; th0.gnd -- GND; th0.probe -- r_th0: Res(10k) -- GND; mcu.adc(t0) -- th0.value",
            "    th1: ThermistorInput",
            "    th1.v3v3 -- V3V3; th1.gnd -- GND; th1.probe -- r_th1: Res(10k) -- GND; mcu.adc(t1) -- th1.value",
            "    mcu.in(btn) -- sw: Button -- GND",
            "    V3V3 -- r_sw: Res(10k) -- mcu.in(btn)",
        ],
        h,
        [
            "        size 104mm x 78mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
        ] + p + pi + ps + ph1 + ph2 + ph3 + pd + pl,
        enclosure='enclosure { wall 2mm; gap 0.5mm; below 3mm; above 1mm; corner 3mm; material "PLA" }',
        limits="limits { quantity 10; ambient 0C..50C }",
        scenario=scenario_usb(True, 45),
    )
    write_project(out_dir, "b19_4l_dense_120", nhl, SIMPLE_FW)
    names.append("b19_4l_dense_120")

    # ------------------------------------------------------------------
    # 20: 4L LARGE ~145 parts: 24V industrial carrier (Input24, Buck5, Buck12, Rail3v3, CanFdEnd, Rs485End, Valve, Thermistor, ShiftOut595, expanders)
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=8, with_12v=True, big_plug="Xt30Plug")
    um, cm = mcu_stm32g474(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "tmp117", "eeprom", "tca9555"])
    us, cs, ps = shift_chain("d20", 1)
    uh1, ch1, ph1 = protected_gh4("j_aux1", "top")
    cd, pd = divider_bank("m20", 2, rng=rng)
    nhl = assemble_nhl(
        "B20Large150", "4L ~145-part 24V industrial controller with dual bucks, valve, CAN FD, RS485",
        u + um + ui + us + uh1 + ["block/can-fd", "block/rs485", "block/valve", "block/thermistor", "connector/screw-terminal", "connector/jst-gh"],
        c + cm + ci + cs + ch1 + cd + [
            "    can: CanFdEnd; can.v5 -- V5; can.v3v3 -- V3V3; can.gnd -- GND; can.silent -- GND; mcu.can(c1) -- can.can",
            "    j_can: Gh4; j_can.P1 -- can.bus.h; j_can.P2 -- can.bus.l; j_can.P3 -- GND; j_can.P4 -- GND",
            "    rs: Rs485End; rs.v3v3 -- V3V3; rs.gnd -- GND; rs.talk -- GND; mcu.uart(u1) -- rs.line",
            "    j_rs: Gh4; j_rs.P1 -- rs.bus.a; j_rs.P2 -- rs.bus.b; j_rs.P3 -- GND; j_rs.P4 -- GND",
            "    v1: Valve; v1.vin -- V24; v1.gnd -- GND; v1.on -- GND",
            "    jv1: Screw2; jv1.P1 -- v1.plus; jv1.P2 -- v1.minus",
            "    th0: ThermistorInput; th0.v3v3 -- V3V3; th0.gnd -- GND; th0.probe -- r_t0: Res(10k) -- GND; mcu.adc(a0) -- th0.value",
        ],
        h,
        [
            "        size 112mm x 84mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 4",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }",
            "        place j_can edge right",
            "        place j_rs edge right",
            "        place jv1 edge bottom",
        ] + p + pi + ps + ph1 + pd,
        limits="limits { quantity 5 }",
        scenario=scenario_24v(True, 45),
    )
    write_project(out_dir, "b20_4l_large_150", nhl, SIMPLE_FW)
    names.append("b20_4l_large_150")

    # ------------------------------------------------------------------
    # 21: 6L ENIG (JLC06161H-3313), ~70 parts, STM32F405 + MCP2518FD + LSM6DSV16X + USB 90ohm pair (within 0.127mm!)
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32f405()
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tmp117", "eeprom"])
    nhl = assemble_nhl(
        "B21SixPairs", "6L ENIG fine-pitch STM32F405 board with length-matched 90ohm differential pair and CAN FD",
        u + um + ui + ["comms/can-controller", "comms/can", "clock/oscillator", "diode/bus-clamp", "imu/lsm6dsv16x", "connector/jst-gh", "memory/spi-flash"],
        c + cm + ci + [
            "    net USB_DP",
            "    net USB_DM",
            "    usb.data.dp -- USB_DP -- mcu.PA12",
            "    usb.data.dm -- USB_DM -- mcu.PA11",
            "    pair USB_DP USB_DM 90ohm within 0.127mm",
            "    osc: Oscillator40MHz",
            "    osc.VDD -- V3V3; osc.GND -- GND; osc.OE -- V3V3",
            "    ctl: Mcp2518fd(crystal: 40MHz)",
            "    ctl.VDD -- V3V3; ctl.VSS -- GND",
            "    osc.OUT -- r_osc: Res(22) -- ctl.OSC1",
            "    V3V3 -- r_cint: Res(100k) -- ctl.INT",
            "    mcu.spi(can_spi) -- ctl.spi",
            "    V3V3 -- r_ccs: Res(10k) -- ctl.CS",
            "    phy: Tcan3414",
            "    phy.VCC -- V3V3; phy.GND -- GND; phy.STB -- GND; phy.SHDN -- GND",
            "    phy.TXD -- ctl.TXCAN; phy.RXD -- ctl.RXCAN",
            "    net CANH; net CANL",
            "    phy.CANH -- CANH; phy.CANL -- CANL",
            "    CANH -- r_can_end: Res(120) -- CANL",
            "    clmp: BusClamp(\"PESD2CAN\")",
            "    clmp.L1 -- CANH; clmp.L2 -- CANL; clmp.COM -- GND",
            "    j_can: Gh4",
            "    j_can.P1 -- CANH; j_can.P2 -- CANL; j_can.P3 -- GND; j_can.P4 -- GND",
            "    fl: W25q128; fl.VCC -- V3V3; fl.GND -- GND; fl.WP -- V3V3; fl.HOLD -- V3V3",
            "    mcu.spi(can_spi).sck -- fl.CLK; mcu.spi(can_spi).mosi -- fl.DI; mcu.spi(can_spi).miso -- fl.DO",
            "    mcu.out(fl_cs) -- fl.CS; V3V3 -- r_fcs: Res(10k) -- fl.CS",
        ],
        h,
        [
            "        size 74mm x 56mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 6",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.25mm }",
            "        place usb.j edge bottom at 37mm",
            "        place usb.clamp at 37mm 13mm",
            "        place mcu at 37mm 30mm",
            "        place j_can edge right",
        ] + pi,
        limits="limits { quantity 5 }",
        scenario=scenario_usb(True, 55),
    )
    write_project(out_dir, "b21_6l_fine_pairs", nhl, SIMPLE_FW)
    names.append("b21_6l_fine_pairs")

    # ------------------------------------------------------------------
    # 22: 6L JLC06161H-7628, 70um outer copper, ENIG, 10A high current, HigherOfTwo + CurrentBothWays + CanFdEnd
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=10, big_plug="Xt30Plug")
    um, cm = mcu_stm32g431(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "eeprom"])
    nhl = assemble_nhl(
        "B22SixHeavy", "6L JLC06161H-7628 70um copper ENIG high-current dual-input power + CAN board",
        u + um + ui + ["block/current-both-ways", "block/can-fd", "connector/screw-terminal", "connector/jst-gh"],
        c + cm + ci + [
            "    net BUS_MON 24V amps 10A",
            "    cbw: CurrentBothWays",
            "    cbw.in -- VIN24",
            "    cbw.out -- BUS_MON",
            "    cbw.vcc -- V3V3",
            "    cbw.gnd -- GND",
            "    mcu.i2c(bus) -- cbw.bus",
            "    V3V3 -- r_cbw_al: Res(10k) -- cbw.too_much",
            "    j_out: Screw2Wide",
            "    j_out.P1 -- BUS_MON",
            "    j_out.P2 -- GND",
            "    can: CanFdEnd; can.v5 -- V5; can.v3v3 -- V3V3; can.gnd -- GND; can.silent -- GND; mcu.can(net) -- can.can",
            "    j_can: Gh4; j_can.P1 -- can.bus.h; j_can.P2 -- can.bus.l; j_can.P3 -- GND; j_can.P4 -- GND",
        ],
        h,
        [
            "        size 86mm x 64mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 6",
            '        stackup "JLC06161H-7628"',
            "        copper 70um",
            "        finish enig",
            "        rules { track 0.2mm; power-track 0.5mm; clearance 0.2mm; via 0.6mm drill 0.3mm }",
            "        place j_out edge right",
            "        place j_can edge top",
        ] + p + pi,
        limits="limits { quantity 5 }",
        scenario=scenario_24v(True, 45),
    )
    write_project(out_dir, "b22_6l_7628_70um", nhl, SIMPLE_FW)
    names.append("b22_6l_7628_70um")

    # ------------------------------------------------------------------
    # 23: 6L ENIG, ~100 parts, ULTRA-FINE 0.4mm PITCH CM5 carrier (Cm5Low + Cm5High, 200 pins!) + USB pair + IMU
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=3, big_plug="Xt30Plug")
    us, cs, ps = shift_chain("c23", 2)
    cd, pd = divider_bank("d23", 4, rng=rng)
    nhl = assemble_nhl(
        "B23SixCm5", "6L ENIG 0.4mm ultra-fine-pitch CM5 dual-100-pin carrier board",
        u + us + ["connector/raspberry-cm5", "connector/usb-c", "diode/usblc6-2sc6", "diode/smf5v0a", "imu/lsm6dsv16x", "switch/ts1187a"],
        c + cs + cd + [
            "    low: Cm5Low",
            "    high: Cm5High",
            "    low.VIN -- V5",
            "    low.GND -- GND",
            "    high.GND -- GND",
            "    low.GPIO_VREF -- V3V3",
            "    V5 -- c5a: Cap(22uF) -- GND",
            "    V5 -- c5b: Cap(22uF) -- GND",
            "    bt: Button; bt.A -- low.nRPIBOOT; bt.B -- GND",
            "    V3V3 -- r_boot: Res(10k) -- low.nRPIBOOT",
            "    usb: UsbC",
            "    net USB_P; net USB_N; net USB_5V",
            "    usb.VBUS -- USB_5V; USB_5V -- tusb: Smf5v0a -- GND; USB_5V -- rusb: Res(10k) -- GND; USB_5V -- cusb: Cap(1uF) -- GND",
            "    usb.GND -- GND; usb.SHELL -- GND",
            "    usb.CC1 -- rcc1: Res(5.1k) -- GND; usb.CC2 -- rcc2: Res(5.1k) -- GND",
            "    USB_P -- usb.DP1; USB_P -- usb.DP2; USB_N -- usb.DN1; USB_N -- usb.DN2",
            "    grd: Usblc6; grd.IO1 -- USB_P; grd.IO2 -- USB_N; grd.VBUS -- V5; grd.GND -- GND",
            "    V5 -- cgrd: Cap(100nF) { near grd.VBUS within 5mm } -- GND",
            "    high.USB_P -- USB_P; high.USB_N -- USB_N",
            "    pair USB_P USB_N 90ohm",
            "    imu: Lsm6dsv16x; imu.Vdd -- V3V3; imu.Vdd_IO -- V3V3; imu.GND -- GND",
            '    imu."SDx/AH1/Qvar1" -- GND; imu."SCx/AH2/Qvar2" -- GND',
            '    imu.SCL -- low.GPIO7; imu.SDA -- low.GPIO6; imu."SDO/SA0" -- low.GPIO5; imu.CS -- low.GPIO4',
            "    V3V3 -- r_ics: Res(10k) -- imu.CS",
        ],
        h,
        [
            "        size 96mm x 74mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 6",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.25mm }",
            "        place low at 34mm 64mm",
            "        place high at 0mm -34mm from low",
            "        place usb edge bottom at 40mm",
            "        place grd at 40mm 14mm rot 90deg",
        ] + p + ps + pd,
        limits="limits { quantity 5 }",
        scenario=scenario_24v(False, 35),
    )
    write_project(out_dir, "b23_6l_cm5_dense", nhl, None)
    names.append("b23_6l_cm5_dense")

    # ------------------------------------------------------------------
    # 24: 6L ENIG, ~95 parts, DOUBLE-SIDED SMD + ABS ENCLOSURE + slot cutout + 3-edge connectors + plungers
    # ------------------------------------------------------------------
    u, c, h, p = usb_power_block(True)
    um, cm = mcu_stm32g474(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["sht40", "bme280", "tmp117", "veml", "eeprom", "tca9555", "pca9685"],
                                 bottom_set={"tmp117", "eeprom", "tca9555"})
    us, cs, ps = shift_chain("s24", 2, bottom_half=True)
    uh1, ch1, ph1 = protected_gh4("j_l", "left")
    uh2, ch2, ph2 = protected_gh4("j_r", "right")
    uh3, ch3, ph3 = protected_header4("j_t", "top")
    nhl = assemble_nhl(
        "B24SixDoubleEnc", "6L ENIG double-sided board with slot cutout, 3-edge connectors, and ABS enclosure",
        u + um + ui + us + uh1 + uh2 + uh3 + ["switch/ts1187a"],
        c + cm + ci + cs + ch1 + ch2 + ch3 + [
            "    mcu.in(b1) -- sw1: Button -- GND; V3V3 -- rb1: Res(10k) -- mcu.in(b1)",
            "    mcu.in(b2) -- sw2: Button -- GND; V3V3 -- rb2: Res(10k) -- mcu.in(b2)",
        ],
        h,
        [
            "        size 84mm x 64mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        cutout 10mm x 2.5mm at 42mm 48mm corner 1mm",
            "        layers 6",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.25mm }",
        ] + p + pi + ps + ph1 + ph2 + ph3,
        enclosure='enclosure { wall 2mm; gap 0.5mm; below 4.5mm; above 1mm; corner 3mm; material "ABS" }',
        limits="limits { quantity 5; ambient 0C..60C }",
        scenario=scenario_usb(True, 45),
    )
    write_project(out_dir, "b24_6l_double_enc", nhl, SIMPLE_FW)
    names.append("b24_6l_double_enc")

    # ------------------------------------------------------------------
    # 25: 6L ENIG MEGA ~145 parts: 24V power tree + STM32G474 + Ethernet(W5500+RJ45) + CAN FD + RS485 + Valve + OLED
    # ------------------------------------------------------------------
    u, c, h, p = power24_block(high_amps=8, with_12v=True, big_plug="Xt30Plug")
    um, cm = mcu_stm32g474(with_xtal=True)
    ui, ci, pi = i2c_peripherals("mcu.i2c(bus)", ["oled"])
    nhl = assemble_nhl(
        "B25SixMega145", "6L ENIG ~145-part full-system robotics controller with Ethernet, CAN FD, RS485, valve, OLED",
        u + um + ui + ["comms/w5500", "block/can-fd", "block/rs485", "block/valve", "connector/screw-terminal", "connector/jst-gh"],
        c + cm + ci + [
            "    eth: Ethernet; eth.v3v3 -- V3V3; eth.gnd -- GND; eth.shield -- GND",
            "    mcu.spi(eth_spi) -- eth.spi; V3V3 -- r_ecs: Res(10k) -- eth.spi.cs",
            "    mcu.out(eth_rst) -- eth.reset; V3V3 -- r_erdy: Res(10k) -- eth.ready",
            "    can: CanFdEnd; can.v5 -- V5; can.v3v3 -- V3V3; can.gnd -- GND; can.silent -- GND; mcu.can(c1) -- can.can",
            "    j_can: Gh4; j_can.P1 -- can.bus.h; j_can.P2 -- can.bus.l; j_can.P3 -- GND; j_can.P4 -- GND",
            "    rs: Rs485End; rs.v3v3 -- V3V3; rs.gnd -- GND; rs.talk -- GND; mcu.uart(u1) -- rs.line",
            "    j_rs: Gh4; j_rs.P1 -- rs.bus.a; j_rs.P2 -- rs.bus.b; j_rs.P3 -- GND; j_rs.P4 -- GND",
            "    v1: Valve; v1.vin -- V24; v1.gnd -- GND; v1.on -- GND",
            "    jv1: Screw2; jv1.P1 -- v1.plus; jv1.P2 -- v1.minus",
        ],
        h,
        [
            "        size 116mm x 84mm",
            "        corner 3mm",
            '        screws "M3" inset 4mm',
            "        layers 6",
            "        finish enig",
            "        rules { track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.25mm }",
            "        place eth.jack edge right",
            "        place j_can edge top",
            "        place j_rs edge top",
            "        place jv1 edge bottom",
        ] + p + pi,
        limits="limits { quantity 5 }",
        scenario=scenario_24v(True, 45),
    )
    write_project(out_dir, "b25_6l_mega_145", nhl, SIMPLE_FW)
    names.append("b25_6l_mega_145")

    return names


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate 25 diverse Nihilo test boards")
    ap.add_argument("out_dir", type=Path)
    ap.add_argument("--seed", type=int, default=707)
    args = ap.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    names = generate_all(args.out_dir, args.seed)
    print(f"Generated {len(names)} boards in {args.out_dir}: {', '.join(names)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
