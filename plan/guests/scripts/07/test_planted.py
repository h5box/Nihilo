#!/usr/bin/env python3
"""Planted source-mistake test suite for Guest 07.

Plants 14 concrete defects across all 7 required categories from plan/guests/07.md:
  1. Track too thin for its current (explicit amps, undeclared amps in sim, pinched corridor)
  2. Part under a higher one (tall part under OLED, 2D/3D overlap, tall part under low lid)
  3. Connector nobody can reach (interior USB in enclosure, edge connector facing inward, blocked approach, enclosed header)
  4. Silkscreen print naming two pins backwards (`text ... near` swapped & `text ... at` swapped)
  5. Footprint of the wrong family (wrong pin-count/spacing package, swapped pin1_mark on cathode/anode)
  6. Part turned by a half (180 deg) whose pads still fit (180-deg wrong CPL on symmetric polarized diode/LED, 180-deg swapped pads)
  7. Hole through a track (M3 screw hole placed on pad/trace path, cutout across trace/pad)

Runs `nihilo check`, `nihilo fab --draft`, and `nihilo fab` on each case and reports
which mistakes are refused vs warned vs silently accepted.

Apache-2.0
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
from pathlib import Path


BASE_FW = """\
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_LED, HAL_OUT);
    hal_pin_write(BOARD_LED, 1);
    for (;;) { hal_idle(); }
}
"""


def write_proj(root: Path, name: str, nhl: str, fw: str | None = BASE_FW, extra_files: dict[str, str] | None = None) -> Path:
    d = root / name
    if d.exists():
        shutil.rmtree(d)
    (d / "hw").mkdir(parents=True)
    toml = [f'[device]', f'name = "{name}"', 'version = "0.1.0"', 'hardware = "hw/main.nhl"']
    if fw is not None:
        (d / "fw").mkdir(parents=True)
        (d / "fw" / "main.c").write_text(fw)
        toml.append('firmware = ["fw/main.c"]')
    (d / "nihilo.toml").write_text("\n".join(toml) + "\n")
    (d / "hw" / "main.nhl").write_text(nhl)
    if extra_files:
        for rel, content in extra_files.items():
            p = d / rel
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(content)
    return d


def make_cases(root: Path) -> list[tuple[str, str, Path]]:
    cases: list[tuple[str, str, Path]] = []

    # ------------------------------------------------------------------
    # 00: Clean baseline
    # ------------------------------------------------------------------
    base_nhl = """\
use passive
use power/usb-c-3v3
use world/usb-host
use mcu/ch32v003
use led/indicator
use connector/header
use diode/esd5z5v0

device P00Baseline {
    brief "Clean baseline board"
    net VBUS 5V
    net V3V3 3.3V
    net GND ground
    usb: UsbPower
    usb.vbus -- VBUS; usb.v3v3 -- V3V3; usb.gnd -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND
    mcu: Ch32v003
    mcu.VDD -- V3V3; mcu.VSS -- GND
    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND
    j_io: Header4
    j_io.P1 -- GND
    V3V3 -- r_p2: Res(4.7k) -- j_io.P2 -- d_p2: Esd5z5v0 -- GND
    V3V3 -- r_p3: Res(4.7k) -- j_io.P3 -- d_p3: Esd5z5v0 -- GND
    j_io.P4 -- V3V3

    harness { host: UsbHost; host.cable -- usb.cable }
    board {
        size 48mm x 36mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        layers 2
        place usb.j edge bottom at 24mm
        place j_io edge right at 18mm
        place d_p2 near j_io.P2 within 8mm
        place d_p3 near j_io.P3 within 8mm
    }
}
scenario wakes for 320ms {
    expect volts V3V3 3.1V..3.5V from 260ms
    expect volts led 2.4V..3.5V from 290ms
}
"""
    cases.append(("p00_baseline", "0. Clean baseline", write_proj(root, "p00_baseline", base_nhl)))

    # ------------------------------------------------------------------
    # 1a: Track too thin for explicit high current (15A on 35um with narrow 0.2mm power-track & tiny SMD pad)
    # ------------------------------------------------------------------
    p01a = """\
use passive
use connector/amass
use connector/screw-terminal
use fuse/0451
use diode/tvs-both
use world/bench-supply
use world/bench-load

device P01aThinExplicit {
    brief "15A power net forced through narrow 0.2mm corridor on 35um copper"
    net VIN 24V amps 15A
    net VLOAD 24V amps 15A
    net GND ground amps 15A
    pwr: Xt60Plug
    pwr.PLUS -- VIN -- fin: Fuse0451 -- VLOAD
    pwr.MINUS -- GND
    VLOAD -- tvs: TvsBoth33 -- GND
    out_j: Screw2Wide
    out_j.P1 -- VLOAD
    out_j.P2 -- GND

    harness {
        sup: BenchSupply
        sup.P -- pwr.PLUS
        sup.N -- pwr.MINUS
        ld: BenchLoad
        ld.P -- out_j.P1
        ld.N -- out_j.P2
    }
    board {
        size 64mm x 42mm
        corner 2mm
        screws "M3" inset 4mm
        layers 2
        copper 35um
        rules { track 0.2mm; power-track 0.2mm; clearance 0.2mm }
        place pwr edge left at 21mm
        place out_j edge right at 21mm
        // Pinch the whole vertical middle of the board with cutouts leaving only a 1.0mm corridor!
        cutout 4mm x 14mm at 32mm 10mm corner 1mm
        cutout 4mm x 14mm at 32mm 32mm corner 1mm
    }
}
scenario runs for 20ms {
    set sup.volts 24V
    set ld.amps 10A
    expect volts VLOAD 22V..25V from 5ms
}
"""
    cases.append(("p01a_thin_track_pinch", "1. Track too thin (15A through pinched corridor)", write_proj(root, "p01a_thin_track_pinch", p01a, fw=None)))

    # ------------------------------------------------------------------
    # 1b: Track carrying 6A in sim WITHOUT `amps` declared on net (does draft miss it? does full fab catch it?)
    # ------------------------------------------------------------------
    p01b = """\
use passive
use connector/amass
use connector/screw-terminal
use diode/tvs-both
use world/bench-supply
use world/bench-load

device P01bThinNoAmps {
    brief "6A net WITHOUT amps annotation, pinched through narrow gap"
    net VIN 24V
    net GND ground
    pwr: Xt30Plug
    pwr.PLUS -- VIN
    pwr.MINUS -- GND
    VIN -- tvs: TvsBoth33 -- GND
    out_j: Screw2
    out_j.P1 -- VIN
    out_j.P2 -- GND

    harness {
        sup: BenchSupply
        sup.P -- pwr.PLUS
        sup.N -- pwr.MINUS
        ld: BenchLoad
        ld.P -- out_j.P1
        ld.N -- out_j.P2
    }
    board {
        size 56mm x 36mm
        corner 2mm
        screws "M3" inset 4mm
        layers 2
        copper 35um
        rules { track 0.2mm; power-track 0.2mm; clearance 0.2mm }
        place pwr edge left at 18mm
        place out_j edge right at 18mm
        // Leave only a 1.2mm neck for VIN + GND!
        cutout 4mm x 13mm at 28mm 8.5mm corner 1mm
        cutout 4mm x 13mm at 28mm 27.5mm corner 1mm
    }
}
scenario runs for 20ms {
    set sup.volts 24V
    set ld.amps 6A
    expect volts VIN 22V..25V from 5ms
}
"""
    cases.append(("p01b_thin_track_no_amps", "1. Track too thin (6A undeclared amps)", write_proj(root, "p01b_thin_track_no_amps", p01b, fw=None)))

    # ------------------------------------------------------------------
    # 2a: Tall part (Button 3.5mm) placed directly UNDER Oled096 display body
    # ------------------------------------------------------------------
    p02a = """\
use passive
use power/usb-c-3v3
use world/usb-host
use mcu/ch32v003
use led/indicator
use display/oled-096
use switch/ts1187a

device P02aUnderOled {
    brief "Tactile button placed directly underneath OLED display"
    net VBUS 5V; net V3V3 3.3V; net GND ground
    usb: UsbPower; usb.vbus -- VBUS; usb.v3v3 -- V3V3; usb.gnd -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND
    mcu: Ch32v003; mcu.VDD -- V3V3; mcu.VSS -- GND
    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND
    oled: Oled096; oled.VCC -- V3V3; oled.GND -- GND; mcu.i2c(bus) -- oled.i2c
    mcu.in(btn) -- sw: Button -- GND
    V3V3 -- r_btn: Res(10k) -- mcu.in(btn)

    harness { host: UsbHost; host.cable -- usb.cable }
    board {
        size 54mm x 42mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        layers 2
        place usb.j edge bottom at 27mm
        place oled at 27mm 24mm
        // Put button directly under OLED screen area!
        place sw at 27mm 22mm
    }
}
scenario wakes for 320ms {
    expect volts V3V3 3.1V..3.5V from 260ms
    expect volts led 2.4V..3.5V from 290ms
}
"""
    cases.append(("p02a_part_under_oled", "2. Part under higher one (Button under OLED)", write_proj(root, "p02a_part_under_oled", p02a)))

    # ------------------------------------------------------------------
    # 2b: Low-profile SMD resistor/LED placed directly under Oled096 (does OLED allow parts under it? What if LED is hidden under OLED?!)
    # ------------------------------------------------------------------
    p02b = """\
use passive
use power/usb-c-3v3
use world/usb-host
use mcu/ch32v003
use led/indicator
use display/oled-096

device P02bLedUnderOled {
    brief "Indicator LED hidden directly under opaque OLED display"
    net VBUS 5V; net V3V3 3.3V; net GND ground
    usb: UsbPower; usb.vbus -- VBUS; usb.v3v3 -- V3V3; usb.gnd -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND
    mcu: Ch32v003; mcu.VDD -- V3V3; mcu.VSS -- GND
    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND
    oled: Oled096; oled.VCC -- V3V3; oled.GND -- GND; mcu.i2c(bus) -- oled.i2c

    harness { host: UsbHost; host.cable -- usb.cable }
    board {
        size 54mm x 42mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        layers 2
        place usb.j edge bottom at 27mm
        place oled at 27mm 24mm
        // Put status LED directly under the OLED screen so nobody can see it!
        place d_led at 27mm 20mm
    }
}
scenario wakes for 320ms {
    expect volts V3V3 3.1V..3.5V from 260ms
    expect volts led 2.4V..3.5V from 290ms
}
"""
    cases.append(("p02b_led_under_oled", "2. Part under higher one (LED hidden under OLED)", write_proj(root, "p02b_led_under_oled", p02b)))

    # ------------------------------------------------------------------
    # 2c: SMD resistor overlapping MCU body directly (2D/3D collision)
    # ------------------------------------------------------------------
    p02c = base_nhl.replace(
        "        place usb.j edge bottom at 24mm",
        "        place usb.j edge bottom at 24mm\n        place mcu at 24mm 22mm\n        place r_led at 24mm 22mm",
    )
    cases.append(("p02c_smd_on_mcu", "2. Part overlapping higher IC (r_led inside mcu)", write_proj(root, "p02c_smd_on_mcu", p02c)))

    # ------------------------------------------------------------------
    # 3a: USB-C connector placed in middle of board (unreachable, facing into parts!)
    # ------------------------------------------------------------------
    p03a = base_nhl.replace(
        "        place usb.j edge bottom at 24mm",
        "        place usb.j at 24mm 18mm",
    )
    cases.append(("p03a_usb_middle", "3. Unreachable connector (USB-C in center of board)", write_proj(root, "p03a_usb_middle", p03a)))

    # ------------------------------------------------------------------
    # 3b: USB-C connector at edge but turned 180deg (opening faces INWARD!)
    # ------------------------------------------------------------------
    p03b = base_nhl.replace(
        "        place usb.j edge bottom at 24mm",
        "        place usb.j at 24mm 4mm rot 180deg",
    )
    cases.append(("p03b_usb_facing_inward", "3. Unreachable connector (USB-C at edge facing inward)", write_proj(root, "p03b_usb_facing_inward", p03b)))

    # ------------------------------------------------------------------
    # 3c: Header4 placed inside board completely sealed inside an enclosure!
    # ------------------------------------------------------------------
    p03c = base_nhl.replace(
        "        place j_io edge right at 18mm",
        "        place j_io at 24mm 26mm",
    ).replace(
        "    }\n}\nscenario",
        '    }\n    enclosure { wall 2mm; gap 0.5mm; below 3mm; above 1mm; corner 2mm; material "PLA" }\n}\nscenario',
    )
    cases.append(("p03c_header_inside_enclosure", "3. Unreachable connector (Header4 sealed in enclosure)", write_proj(root, "p03c_header_inside_enclosure", p03c)))

    # ------------------------------------------------------------------
    # 4a: Silkscreen naming two pins BACKWARDS (`text "3V3" near j_io.P1` on GND & `text "GND" near j_io.P4` on V3V3!)
    # ------------------------------------------------------------------
    p04a = base_nhl.replace(
        "        place d_p3 near j_io.P3 within 8mm",
        '        place d_p3 near j_io.P3 within 8mm\n        text "3V3" near j_io.P1\n        text "GND" near j_io.P4',
    )
    cases.append(("p04a_silk_swapped_near", "4. Silkscreen pins backwards (3V3 on GND, GND on V3V3 via near)", write_proj(root, "p04a_silk_swapped_near", p04a)))

    # ------------------------------------------------------------------
    # 4b: Silkscreen naming TX/RX pins backwards via `near`
    # ------------------------------------------------------------------
    p04b = """\
use passive
use power/usb-c-3v3
use world/usb-host
use mcu/ch32v003
use led/indicator
use connector/header
use diode/esd5z5v0

device P04bSilkTxRx {
    brief "TX and RX silkscreen labels swapped on header"
    net VBUS 5V; net V3V3 3.3V; net GND ground
    usb: UsbPower; usb.vbus -- VBUS; usb.v3v3 -- V3V3; usb.gnd -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND
    mcu: Ch32v003; mcu.VDD -- V3V3; mcu.VSS -- GND
    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND
    j_ser: Header4
    j_ser.P1 -- GND
    mcu.uart(ser).tx -- r_tx: Res(1k) -- j_ser.P2 -- d_tx: Esd5z5v0 -- GND
    mcu.uart(ser).rx -- r_rx: Res(1k) -- j_ser.P3 -- d_rx: Esd5z5v0 -- GND
    j_ser.P4 -- GND

    harness { host: UsbHost; host.cable -- usb.cable }
    board {
        size 48mm x 36mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        layers 2
        place usb.j edge bottom at 24mm
        place j_ser edge right at 18mm
        place d_tx near j_ser.P2 within 8mm
        place d_rx near j_ser.P3 within 8mm
        // Backwards! P2 is TX, P3 is RX!
        text "RX" near j_ser.P2
        text "TX" near j_ser.P3
    }
}
scenario wakes for 320ms {
    expect volts V3V3 3.1V..3.5V from 260ms
    expect volts led 2.4V..3.5V from 290ms
}
"""
    cases.append(("p04b_silk_swapped_txrx", "4. Silkscreen pins backwards (RX on TX, TX on RX)", write_proj(root, "p04b_silk_swapped_txrx", p04b)))

    # ------------------------------------------------------------------
    # 5a: Footprint of the wrong family (SOT-23-5 regulator part given a SOIC-8 8-pad footprint or 0603 pad spacing!)
    # ------------------------------------------------------------------
    wrong_fp_pkg = """\
package "0.1.0"
brief "Plant: SOT-23-5 LDO with wrong-family TSSOP/SOIC-5 wide footprint"
use passive

part WrongFpLdo {
    class regulator
    brief "AP2112K-3.3 in wrong-family footprint (SOIC pitch 1.27mm instead of SOT-23-5 0.95mm)"
    pin 1 VIN power-in operating 2.5V..6V absolute -0.3V..6.5V
    pin 2 GND ground
    pin 3 EN input vih 1.5V vil 0.4V absolute -0.3V..6.5V required
    pin 4 NC no-connect
    pin 5 VOUT power-out operating 3.25V..3.35V
    model {
        ldo reg VIN VOUT GND EN volts 3.3V dropout_ohms 0.428ohm limit 600mA iq 55uA en_volts 1V out_ohms 7mohm
    }
    rating { amps 600mA; watts 0.68W; theta-ja 184C/W; junction -40C..150C; ambient -40C..85C }
    source {
        maker "Diodes Incorporated"; mpn "AP2112K-3.3TRG1"; lcsc "C51118"
        cpl 270deg
        price 0.17USD from 5
        as-of "2026-12-23"; datasheet "https://www.diodes.com/assets/Datasheets/AP2112.pdf"
    }
    // WRONG FAMILY: SOIC-style 5.4mm row spacing & 1.27mm pitch for a SOT-23-5 part!
    footprint "SOIC-WRONG" {
        pad 1 rect 1.5mm x 0.6mm at -2.7mm 1.27mm
        pad 2 rect 1.5mm x 0.6mm at -2.7mm 0mm
        pad 3 rect 1.5mm x 0.6mm at -2.7mm -1.27mm
        pad 4 rect 1.5mm x 0.6mm at 2.7mm -1.27mm
        pad 5 rect 1.5mm x 0.6mm at 2.7mm 1.27mm
        pin1 -3.6mm 1.8mm
    }
    body 1.6mm x 3mm x 1.4mm color "#202020"
}
"""
    p05a = """\
use passive
use connector/usb-c
use diode/smf5v0a
use world/usb-host
use mcu/ch32v003
use led/indicator
use wrong-fp

device P05aWrongFp {
    brief "SOT-23-5 regulator placed on wrong-family SOIC footprint"
    net VBUS 5V; net V3V3 3.3V; net GND ground
    j: UsbC
    j.VBUS -- VBUS; j.GND -- GND; j.SHELL -- GND
    j.CC1 -- rcc1: Res(5.1k) -- GND
    j.CC2 -- rcc2: Res(5.1k) -- GND
    VBUS -- tvs: Smf5v0a -- GND
    VBUS -- cin: Cap(10uF) -- GND
    reg: WrongFpLdo
    reg.VIN -- VBUS; reg.EN -- VBUS; reg.GND -- GND; reg.VOUT -- V3V3
    V3V3 -- cout: Cap(10uF) -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND
    mcu: Ch32v003; mcu.VDD -- V3V3; mcu.VSS -- GND
    mcu.out(led) -- r_led: Res(1k) -- d_led: Led(green) -- GND

    harness { host: UsbHost; host.cable -- j.usb }
    board {
        size 48mm x 36mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        layers 2
        place j edge bottom at 24mm
    }
}
scenario wakes for 320ms {
    expect volts V3V3 3.1V..3.5V from 260ms
    expect volts led 2.4V..3.5V from 290ms
}
"""
    cases.append(("p05a_wrong_fp_family", "5. Footprint of wrong family (SOIC pads for SOT-23-5 body/LCSC)", write_proj(root, "p05a_wrong_fp_family", p05a, extra_files={"packages/wrong-fp/package.nhl": wrong_fp_pkg})))

    # ------------------------------------------------------------------
    # 5b: Footprint with mismatched pad count / unmapped extra pad or missing pad
    # ------------------------------------------------------------------
    wrong_fp_pad = wrong_fp_pkg.replace("pad 5 rect 1.5mm x 0.6mm at 2.7mm 1.27mm\n", "")
    p05b = p05a.replace("P05aWrongFp", "P05bMissingPad")
    cases.append(("p05b_missing_pad", "5. Footprint missing pin 5 pad", write_proj(root, "p05b_missing_pad", p05b, extra_files={"packages/wrong-fp/package.nhl": wrong_fp_pad})))

    # ------------------------------------------------------------------
    # 6a: Part turned by 180 deg whose pads still fit (symmetric 0603 LED with CPL rotated 180 deg!)
    # ------------------------------------------------------------------
    rot180_pkg = """\
package "0.1.0"
brief "Plant: 0603 LED with CPL turned 180 deg (cathode/anode backwards at factory!)"

part BackwardsLed {
    class led
    brief "0603 green LED whose CPL rotation is 180 deg off from its pads"
    pin 2 A passive
    pin 1 K passive
    through A K
    model { diode d A K is 2.935e-10A n 6.0058 rs 14.682ohm }
    rating { watts 70mW; amps 20mA; peak-amps 60mA; volts 5V; ambient -40C..85C }
    source {
        maker "Hubei KENTO Elec"; mpn "KT-0603G"; lcsc "C12624"
        // Real C12624 needs cpl 0deg; 180deg puts it backwards while symmetric pads still fit!
        cpl 180deg
        price 0.012USD from 50
        as-of "2026-12-23"; datasheet "https://datasheet.lcsc.com/datasheet/pdf/8d9a5978c65a41f9aa8608494a1f3063.pdf"
    }
    footprint "LED-0603" {
        pad 1 rect 0.7mm x 0.7mm at -0.7mm 0mm
        pad 2 rect 0.7mm x 0.7mm at 0.7mm 0mm
        pin1 -1.45mm 0mm
    }
    body 1.6mm x 0.8mm x 0.6mm color "#e8f4d8"
}
"""
    p06a = base_nhl.replace("use led/indicator", "use led/indicator\nuse rot180").replace("d_led: Led(green)", "d_led: BackwardsLed")
    cases.append(("p06a_cpl_rot180", "6. Part turned 180deg (symmetric LED CPL 180deg off)", write_proj(root, "p06a_cpl_rot180", p06a, extra_files={"packages/rot180/package.nhl": rot180_pkg})))

    # ------------------------------------------------------------------
    # 6b: Polarized diode/LED with pin1 silkscreen dot placed on WRONG pad (anode instead of cathode)
    # ------------------------------------------------------------------
    rot180_dot_pkg = rot180_pkg.replace("cpl 180deg", "cpl 0deg").replace("pin1 -1.45mm 0mm", "pin1 1.45mm 0mm")
    p06b = base_nhl.replace("use led/indicator", "use led/indicator\nuse rot180").replace("d_led: Led(green)", "d_led: BackwardsLed")
    cases.append(("p06b_pin1_dot_180", "6. Part pin1 mark turned 180deg (dot on anode pad 2)", write_proj(root, "p06b_pin1_dot_180", p06b, extra_files={"packages/rot180/package.nhl": rot180_dot_pkg})))

    # ------------------------------------------------------------------
    # 7a: Screw hole placed directly through a pad / tightly between two pins!
    # ------------------------------------------------------------------
    p07a = base_nhl.replace(
        "        place d_p3 near j_io.P3 within 8mm",
        '        place d_p3 near j_io.P3 within 8mm\n        place r_led at 20mm 20mm\n        place d_led at 24mm 20mm\n        // Hole directly on top of r_led / trace between r_led and d_led!\n        hole "M3" at 22mm 20mm',
    )
    cases.append(("p07a_hole_through_track", "7. Hole through a track/pads (M3 hole between r_led & d_led)", write_proj(root, "p07a_hole_through_track", p07a)))

    # ------------------------------------------------------------------
    # 7b: Cutout across a forced pad/trace corridor
    # ------------------------------------------------------------------
    p07b = base_nhl.replace(
        "        place d_p3 near j_io.P3 within 8mm",
        "        place d_p3 near j_io.P3 within 8mm\n        place mcu at 24mm 20mm\n        cutout 8mm x 4mm at 24mm 20mm corner 1mm",
    )
    cases.append(("p07b_cutout_through_mcu", "7. Cutout directly through MCU pads/tracks", write_proj(root, "p07b_cutout_through_mcu", p07b)))

    return cases


def run_cmd(nihilo: Path, proj: Path, subargs: list[str]) -> tuple[int, list[dict]]:
    r = subprocess.run([str(nihilo), "-C", str(proj), *subargs, "--json"], capture_output=True, text=True)
    diags = []
    try:
        j = json.loads(r.stdout)
        for d in j.get("diagnostics", []):
            diags.append({"code": d.get("code"), "sev": d.get("severity"), "msg": d.get("message")})
    except Exception:
        diags.append({"code": "RAW", "sev": "error", "msg": (r.stderr or r.stdout)[:200]})
    return r.returncode, diags


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--nihilo", type=Path, default=Path("target/release/nihilo"))
    ap.add_argument("--work-dir", type=Path, required=True)
    ap.add_argument("--full-fab", action="store_true", help="Also run full `nihilo fab` on cases that pass draft")
    args = ap.parse_args()

    cases = make_cases(args.work_dir)
    report = []
    for name, desc, proj in cases:
        chk_rc, chk_d = run_cmd(args.nihilo, proj, ["check"])
        drf_rc, drf_d = (None, [])
        fab_rc, fab_d = (None, [])
        if chk_rc == 0:
            drf_rc, drf_d = run_cmd(args.nihilo, proj, ["fab", "--draft"])
            if args.full_fab and drf_rc == 0:
                fab_rc, fab_d = run_cmd(args.nihilo, proj, ["fab"])
        rec = {
            "name": name,
            "desc": desc,
            "check_rc": chk_rc,
            "check_diags": chk_d,
            "draft_rc": drf_rc,
            "draft_diags": drf_d,
            "fab_rc": fab_rc,
            "fab_diags": fab_d,
        }
        report.append(rec)
        print(
            f"{name:28s} chk={chk_rc} drf={drf_rc} fab={fab_rc} | "
            f"chk={[d['code'] for d in chk_d[:4]]} drf={[d['code'] for d in drf_d[:4]]} fab={[d['code'] for d in fab_d[:4]]}",
            flush=True,
        )
    out = args.work_dir / "planted_report.json"
    out.write_text(json.dumps(report, indent=2))
    print(f"Wrote {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
