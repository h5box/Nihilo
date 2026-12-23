# The source language

A project is a directory:

```
nihilo.toml        name, version, which files belong to it
hw/main.nhl        the hardware, as text
fw/*.c             the firmware
packages/          the project's own packages, same layout as registry/ (optional)
nihilo.lock        package hashes and pin assignments; commit it
build/             everything generated; do not commit it
```

```toml
[device]
name = "sentinel"
version = "0.1.0"
hardware = "hw/main.nhl"          # default
firmware = ["fw/main.c"]          # omit for a device without firmware
defines = { LOG_LEVEL = "1" }     # optional macros
```

## Statements

There are three kinds of statement, separated by line ends or `;`.

```
word argument argument .. { block }       a setting
name: Type(argument, key: argument) { }   a part or a module
a -- b.PIN -- c: Res(1k) -- GND           wires, left to right
```

A chain may continue on the next line if that line starts with `--`. Comments
start with `//`. Order does not matter: anything may be used before it is
declared.

**Numbers carry units.** `10k`, `4.7uF`, `3.3V`, `44mm`, `-20C`, `2%`, `500ms`,
`0.12USD`, `0x44`, `16KiB`, `90deg`, `115200baud`, `250C/W`. A bare number is a
plain count, except that resistances may drop the unit: `Res(10k)`. A range is
`3.2V..3.4V`, `..300ns` or `1mA..`. A list is `[330, 470, 1k]`.

**Names** may contain letters, digits, `_` and `-`. Write a name in quotes when it
starts with a digit.

## A device

```
use passive
use mcu/ch32v003
use sensor/sht40
use display/oled-096
use led/indicator
use sounder/mlt8530
use switch/ts1187a
use connector/header
use power/usb-c-3v3
use world/usb-host
use world/terminal

device Sentinel {
    brief "Room climate monitor"

    net V3V3 3.3V                    // a supply with its nominal voltage
    net GND ground
    net VREF                         // a plain signal

    usb: UsbPower                    // a module: socket, regulator and what they need
    usb.v3v3 -- V3V3
    usb.gnd -- GND

    mcu: Ch32v003
    env: Sht40
    V3V3 -- mcu.VDD
    V3V3 -- env.VDD
    GND -- mcu.VSS
    GND -- env.VSS

    mcu.i2c(bus) -- env.i2c                         // a whole interface at once
    mcu.out(led) -- rled: Res(1k) -- dled: Led(green) -- GND
    mcu.in(key) -- sw: Button -- GND
    V3V3 -- rtop: Res(10k) -- VREF -- rbot: Res(10k) -- GND
    mcu.adc(level) -- VREF

    buzzer: Buzzer
    buzzer.vcc -- V3V3
    buzzer.gnd -- GND
    mcu.pwm(buzz, out: PD2) -- buzzer.drive         // insist on a pin

    link: Header4
    link.P1 -- GND
    mcu.uart(serial).tx -- rtx: Res(470) -- link.P2   // one wire of an interface
    mcu.uart(serial).rx -- rrx: Res(470) -- link.P3

    oled: Oled096
    oled.VCC -- V3V3
    oled.GND -- GND
    mcu.i2c(bus) -- oled.i2c                        // the same function once more
    V3V3 -- c1: Cap(100nF) -- GND
}
```

`net NAME 3.3V` declares a supply. Wiring two different supplies together is an
error, always. Every device needs exactly one `ground` net.

**What can end a wire:** a net; `part.PIN`; `part.port` or `part.port.role`; a
part with an obvious way through it (resistor, capacitor, diode, LED, switch), in
the direction the package defines (anode to cathode); a module's port as
`module.port`; or a microcontroller function.

**Microcontroller functions.** `mcu.i2c(bus)` asks for *some* I2C peripheral and
calls it `bus`. The compiler picks pins and peripherals so that everything fits,
writes the choice to `nihilo.lock`, keeps it stable from then on, and tells the
firmware through `board.h` (`BOARD_BUS`). Kinds: `out`, `in`, `pwm` (role `out`),
`adc` (role `in`), `i2c` (`sda`, `scl`), `uart` (`tx`, `rx`), `spi` (`sck`,
`mosi`, `miso`). Wires are named from the microcontroller's side on both ends: `tx` is
the one it sends on, so whole interfaces connect without crossing. The same label
always means the same function. `role: PIN` fixes
a pin. A pin wired by name (`mcu.PD4 -- ..`) is taken and will not be assigned.

### Board

```
board {
    size 50mm x 38mm
    corner 2mm
    screws "M2.5" inset 3.5mm            // one hole in every corner
    hole "M2.5" at 10mm 20mm             // a single one
    layers 2;  thickness 1.6mm;  copper 35um;  color white
    test-points auto                     // or none
    rules { track 0.2mm; power-track 0.4mm; clearance 0.2mm; via 0.6mm drill 0.3mm; edge 0.3mm; silk-text 1mm }

    place usb.j edge bottom at 22mm      // reaches through this edge; `at` runs along it
    place oled at 22mm 19mm rot 180deg   // exact
    place c1 near mcu.VDD within 2mm
    place env away usb.ldo 12mm          // at least
    place rled bottom
}
```

Everything not placed is placed by the compiler. The same words work in a block
behind a part: `c1: Cap(100nF) { near mcu.VDD within 2mm }`.

### Enclosure, limits, search

```
enclosure { wall 2mm; gap 0.4mm; below 3mm; above 0.8mm; corner 3mm; material "PLA"; color "#2b2f36" }

limits { quantity 100; cost 8USD; ambient -10C..50C; supply-current 60mA; size 60mm x 50mm x 25mm; board-temperature 70C }

evolve {
    vary rled in 220ohm..4.7k            // every stocked value in the range
    vary usb.cout in [4.7uF, 10uF, 22uF] // parts inside modules too
    minimize cost
    minimize supply-current
    require current dled 1mA..5mA
    require rise-time bus.sda ..300ns
    require ripple V3V3 ..50mV
}
```

Metrics: `cost`, `bom-lines`, `supply-current`, `current PART`, `peak-current
PART`, `rise-time NET`, `ripple NET`.

### Outside world

Parts of class `harness` exist only in simulation and only inside `harness`:

```
harness {
    host: UsbHost
    host.cable -- usb.cable
    term: Terminal(115200baud)
    term.GND -- GND
    term.RX -- link.P2
    term.TX -- link.P3
}
```

## Scenarios

A scenario is a story and what must hold. `sim` runs them all, `evolve` uses them
to judge variants, `redteam` to judge damage.

```
scenario too-hot for 4s {
    ambient 25C                                        // default
    at 1s set env.temperature 45C over 500ms           // a knob of a part
    at 2s press sw for 80ms                            // same as pulsing its `pressed`
    at 2s pulse host.volts 0V for 5ms                  // and back
    at 3s send term "status\n"
    at 3s ambient 60C over 1s

    expect volts V3V3 3.2V..3.4V from 20ms             // `from` and `to` are optional
    expect current mcu ..10mA from 1s to 2s            // average over the window
    expect frequency buzz 2.6kHz..2.8kHz from 1.8s to 2s
    expect pulses led 3..5
    expect lit oled 200..                              // pixels lit at the end
    expect term "ALARM" by 2s
    expect term never "ERR"
}
```

Nets are named by net name, function label (`led`, `bus.sda`) or pin
(`mcu.PD4`). For several devices at once:

```
scenario relay for 3s {
    nodes 3 chain term          // what node k sends from `term`, node k+1 receives there
    at 1s node 0 press sw
    expect node 2 term "T=" by 2s
}
```

A stimulus called `temperature` follows the ambient until it is set.

## What the compiler adds

Every addition is reported with its reason, and nothing you wrote yourself is
duplicated.

| code | adds |
|---|---|
| `I001` | the decoupling capacitors datasheets ask for |
| `I002` | I2C pull-ups, sized for bus capacitance and speed |
| `I003` | pull resistors for pins that must not float |
| `I004` | a level shifter where a driver's voltage does not suit an input |
| `I005` | test points for supplies, programming and serial, unless a through-hole contact offers one |

Added parts have paths such as `env.c_vdd`, `bus.r_sda`, `mcu.c_pd7` and can be
placed, varied and measured like any other. Capacitors get at least twice the
voltage they will see unless you name one.

## Packages

A package is a directory with a `package.nhl`: any number of parts and modules,
plus the files they refer to.

```
package "1.0.0"
brief "Humidity and temperature sensor with I2C"
use passive

part Sht40 {
    class sensor
    brief "Sensirion SHT40-AD1B"

    pin 1 SDA open-drain supply VDD vih 0.7 vil 0.3 over-supply 0.3V
    pin 2 SCL input supply VDD vih 0.7 vil 0.3 over-supply 0.3V
    pin 3 VDD power-in operating 1.08V..3.6V
    pin 4 VSS ground
    port i2c I2C { sda SDA; scl SCL; address 0x44; max 1MHz }
    need decoupling VDD 100nF within 3mm

    rating { ambient -40C..125C; esd-hbm 2kV }
    stimulus temperature 25C -40C..125C "air temperature at the sensor"
    stimulus humidity 45% 0%..100% "relative humidity"
    behavior "sht40.c" { symbol sht40; supply VDD on 1V off 0.9V }
    driver "sht40_drv.c" "sht40_drv.h"

    source { maker "Sensirion"; mpn "SHT40-AD1B-R2"; lcsc "C2909890"; price 1.65USD; price 1.17USD from 100
             as-of "2026-12-23"; datasheet "https://.." }

    footprint "DFN-4" { dual 4 pitch 0.8mm span 1.6mm pad 0.6mm x 0.4mm; pin1 -1mm 0.9mm }
    body 1.5mm x 1.5mm x 0.54mm color "#202020"
}
```

**`class`** sets the letter of the designator and what the checks expect: `resistor`,
`capacitor`, `inductor`, `diode`, `led`, `transistor`, `regulator`, `mcu`, `sensor`,
`display`, `logic`, `connector`, `switch`, `sounder`, `test-point`, `harness` or
`other`.

**`pin <pads..> NAME <kind> <attributes..>`** Several pads may carry one pin. Kinds:
`power-in`, `power-out`, `ground`, `input`, `output`, `bidir`, `open-drain`,
`analog`, `passive`, `no-connect`. Attributes:

| attribute | meaning |
|---|---|
| `supply VDD` | the pin that powers this input/output cell |
| `operating 3V..3.6V` | recommended voltage at the pin; for `power-out` the output voltage |
| `absolute -0.3V..6V` | absolute maximum against ground |
| `over-supply 0.3V` | absolute maximum above the cell's own supply; also means there are clamp diodes |
| `vih 0.7`, `vih 1.4V`, `vih 0.22 0.956V` | guaranteed-high level: share of the supply, fixed, or both added; `vil` alike |
| `drive 40ohm`, `pull 45k` | output and internal pull resistance |
| `max 20mA`, `leakage 1uA`, `capacitance 5pF` | |
| `required` | must be wired even though nothing drives it |

`cell io { supply VDD; vih 0.7; .. }` gives a set of attributes a name;
`pin 5 PA1 bidir cell io` uses it.

**Parameters and catalogs** make one part stand for a series:

```
part Res {
    class resistor
    param value resistance
    param tolerance ratio 1%
    catalog "resistors.csv"
    ..
}
```

`param NAME TYPE [at-least] [default]`; types: `resistance capacitance inductance
voltage current power frequency time length temperature ratio baud number text`.
`Res(1k)` and `Res(value: 1k)` are the same. The catalog is a CSV file whose
columns are parameters plus any of `mpn maker lcsc usd basic footprint lifecycle
datasheet as_of`. Of the rows that match, those still recommended by the maker come
first, then those stocked on the assembly line (`basic`), then the cheapest.
`at-least` parameters accept larger values. Further columns may be used in `model`. Prices are `0.0012` or `100:0.0012 1000:0.0009`. No row, no part:
Nihilo does not invent components.

**`model { .. }`** is the electrical model, made of circuit elements between pins
(or freely named internal nodes):

```
model {
    resistor coil P m ohms 16ohm
    inductor l m N henries 1mH
}
```

| element | terminals | parameters (default) |
|---|---|---|
| `resistor` | a b | `ohms`, `tc` (0) per °C |
| `capacitor` | a b | `farads`, `esr` (0), `v_half` (0 = constant): voltage that leaves half of the capacitance |
| `inductor` | a b | `henries`, `dcr` (0) |
| `diode` | anode cathode | `is`, `n` (1), `rs` (0), `cj` (0), `bv` (0 = none), `rbv` (1), `tc_v` (-2mV) |
| `nmos`, `pmos` | drain gate source | `vto`, `kp`, `lambda` (0), `rds` (0), `cgs cgd cds` (0), `body_is` (1e-12), `body_n` (1), `body_rs` (0.01) |
| `ldo` | in out gnd enable | `volts`, `dropout_ohms`, `limit`, `short` (0 = no foldback): limit into a short, `dropout_volts` (0), `iq` (0), `en_volts` (0), `out_ohms` (0.02), `line` (0.001), `soft_start` (0) |
| `switch` | a b | `ron` (0.05), `roff` (1e9), `closed` (0) |
| `supply` | plus minus | `volts`, `ohms` (0.1) |
| `load` | plus minus | `amps`, `volts_min` (0.5) |

A value is a number, a parameter, a catalog column, or a stimulus of the part, in
which case it follows the stimulus while the simulation runs.

**`behavior "file.c"`** adds what circuit elements cannot express, written in C
against `nh_model.h`. **`mcu { .. }`** makes the part a processor:
`isa rv32ec; flash 16KiB at 0x0; ram 2KiB at 0x20000000; startup "a.c" "b.c";
linker-script "x.ld"; include "fw"; cflags "-Os"`.

**`function`** lists what a microcontroller can do on which pins:

```
function pwm out {
    map PD2 TIM1 channel 1 { remap TIM1 0 }
    map PC6 TIM1 channel 1 { remap TIM1 1 }
}
```

Two functions can coexist if they use different pins, do not claim the same
channel, and agree on every `remap` field both mention.

**`need`** states what the datasheet demands around the part: `decoupling PIN 100nF
within 3mm`, `pull-up PIN 10k`, `pull-down PIN 10k`, `access PIN`.

**Footprints** are drawn in millimetres, y up, origin at the pick-and-place centre:

```
footprint "0603" {
    pad 1 roundrect 0.8mm x 0.95mm at -0.825mm 0mm
    pad 2 roundrect 0.8mm x 0.95mm at 0.825mm 0mm
}
footprint "USB-C" {
    pad A4 smd rect 0.6mm x 1.45mm at -2.4mm 4.04mm
    pad S1 tht oval 1mm x 2.1mm at -4.32mm 3.1mm drill 0.6mm x 1.7mm
    hole 0.65mm at -2.89mm 2.6mm           // unplated
    edge bottom 3.65mm                     // the board ends here, on this side
    courtyard 9mm x 8mm;  silk -4mm -2mm to 4mm -2mm;  pin1 -3mm 5mm;  cpl-rotation 180deg
}
```

`dual 20 pitch 0.65mm span 5.8mm pad 1.5mm x 0.4mm` draws two rows, pin 1 top left,
counting counter-clockwise; `span` is between the pad centres.

**Mechanics:** `body W x D x H [at x y z] [color "#rrggbb"]` and `opening
plug|window|button|light|vent|sound W x H [at x y z]`, what the enclosure must
leave open.

**Modules** bundle parts, wiring and layout knowledge:

```
module UsbPower {
    param limit current 500mA
    port vbus 5V
    port gnd ground
    port sense                            // a plain signal
    port cable USB { vbus j.VBUS; gnd j.GND; cc1 j.CC1; cc2 j.CC2 }

    j: UsbC
    j.VBUS -- vbus
    j.GND -- gnd
    j.CC1 -- rcc1: Res(5.1k) -- gnd
    layout { place rcc1 near j.CC1 within 5mm }
}
```

A module's port is a net of the module, or an interface that lists its roles.
Interfaces: `i2c uart spi in out pwm adc swio usb`. From outside:
`usb: UsbPower(limit: 1A)`, `usb.vbus`, `usb.cable`, `usb.rcc1`.
