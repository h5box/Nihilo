# The source language

For whoever writes a device or a machine. docs/PACKAGES.md is for whoever writes a part.

A project is a directory:

```
nihilo.toml        name, version, which files belong to it
hw/main.nhl        the hardware, as text
fw/*.c             the firmware
packages/          the project's own packages (optional), such as packages/my/level/package.nhl
nihilo.lock        the packages the device was judged with, and its pins, written by Nihilo; commit it, and copy it with the sources: without it the pins
                   are chosen anew, and a finished board needs the firmware that was made for its own
nihilo.board       the finished board, written by `nihilo fab` once it passes; commit it: as long as it fits the source nothing
                   on the board moves, whatever a later Nihilo would do. Delete it to have the board laid out anew
nihilo.copper      what is poured on that board, for the program alone; commit it with the board. Where it is lost it is made anew
build/             everything generated; do not commit it
```

```toml
nihilo = 1                        # the language, hal.h and nh_model.h that this is written for; 1 if the line is missing

[device]
name = "sentinel"
version = "0.1.0"
hardware = "hw/main.nhl"          # default
firmware = ["fw/main.c"]          # omit without firmware
defines = { LOG_LEVEL = "1" }     # optional macros
```

There is one number for all that one writes against, and `nihilo init` puts today's there. It rises when something that was written
before would mean another thing. A program that is older than the source says so and reads nothing else (E006). In C it is
`NIHILO_API`, and a package says `needs nihilo 1`.

`firmware = ["fw/old.bin"]` takes one finished image, the bytes of the flash; it does not follow when the hardware changes.

`memory = "ram"` below the sources puts the whole program into the RAM, for a chip that takes one there, now the RP2040: `nihilo firmware` then
writes a `.uf2` that its drive starts at once, and its flash keeps what it had. It is gone with the next reset.

**Several controllers** have firmware of their own, by their path:

```toml
[firmware.hub]
sources = ["fw/hub.c", "fw/protocol.c"]

[firmware.radio]                  # in a module: [firmware."wireless.mcu"]
sources = ["fw/radio.c", "fw/protocol.c"]
defines = { CHANNEL = "7" }       # beside those of [device]
```

Each `board.h` names all parts but only its own functions. If both have a `led`, say `hub.led` and `radio.led`.

**A machine** has `[machine]` in place of `[device]`. Its devices lie in directories below it, or where a table says:

```toml
[machine]
name = "arm"

[machine.devices]
joint = "../joint"                # called by the name on the left
```

## Statements

There are three kinds, separated by line ends (LF, CR LF or CR) or `;`, in any order:

```
word argument argument .. { block }       a setting
name: Type(argument, key: argument) { }   a part or a module
a -- b.PIN -- c: Res(1k) -- GND           wires, left to right
```

A chain goes on in a line that begins with `--`. Comments begin with `//`.

**Numbers carry units:** `10k`, `4.7uF`, `3.3V`, `44mm`, `-20C`, `2%`, `500ms`, `0.12USD`, `0x44`, `16KiB`, `90deg`,
`115200baud`, `250C/W`, `20N`, `12Nm`. A bare number is a count; only resistances may drop the unit: `Res(10k)`.
Ranges are `3.2V..3.4V`, `..300ns`, `1mA..`; a list is `[330, 470, 1k]`.

**Names** have letters, digits, `_` and `-`, and begin with a letter or `_`. Pins and pads are called as in their
datasheet, also `1B` or `3V3`; other signs need quotes: `pin 5 "D+" passive`, `u."D+" -- DP`.

**Many of a kind.** `repeat n 1..60 { .. }` writes its block once for each number, in devices, machines and packages, and `$n` is that number:

```
repeat n 1..19 {
    lamp$n: Lamp { on rail at $n*400mm-200mm 0mm 5mm }
    cable c$n from lamp$n/j to lamp$n+1/j { length 400mm; section 0.5mm2 }
}
```

In a name `$n` and `$n+1` stand for whole numbers, elsewhere `$n`, `$n*400mm-200mm` or `$r*20+$n-20` for a number. One `repeat` may stand in
another. A text in quotes stays as it is.

## A device

```
use passive
use mcu/ch32v003, sensor/sht40, display/oled-096
use led/indicator, led/ws2812b
use diode/m7, diode/esd5z5v0
use sounder/mlt8530
use switch/ts1187a
use connector/header
use power/usb-c-3v3
use world/usb-host
use world/terminal

device Sentinel {
    brief "Room climate monitor"
    note "Hang it where the sun does not reach it."

    net V3V3 3.3V
    net GND ground
    net LEVEL
    net VRGB 4.2V                    // behind a diode and a resistor

    usb: UsbPower                    // a module: socket and regulator
    usb.v3v3 -- V3V3
    usb.gnd -- GND

    mcu: Ch32v003
    env: Sht40
    V3V3 -- mcu.VDD
    V3V3 -- env.VDD
    GND -- mcu.VSS
    GND -- env.VSS

    mcu.i2c(bus) -- env.i2c                         // a whole interface
    mcu.out(led) -- rled: Res(1k) -- dled: Led(green) -- GND
    mcu.in(key) -- sw: Button -- GND
    usb.vbus -- rtop: Res(10k) -- LEVEL -- rbot: Res(10k) -- GND
    mcu.adc(level) -- LEVEL

    buzzer: Buzzer
    buzzer.vcc -- V3V3
    buzzer.gnd -- GND
    mcu.pwm(buzz, out: PD2) -- buzzer.drive         // insist on a pin

    link: Header4
    link.P1 -- GND
    mcu.uart(serial).tx -- rtx: Res(470) -- link.P2   // one wire of an interface
    mcu.uart(serial).rx -- rrx: Res(4.7k) -- link.P3
    link.P2 -- dtx: Esd5z5v0 -- GND                   // whoever plugs in may carry 8 kV
    link.P3 -- drx: Esd5z5v0 -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND                  // see "A terminal feeds the device"

    oled: Oled096
    oled.VCC -- V3V3
    oled.GND -- GND
    mcu.i2c(bus) -- oled.i2c                        // the same function once more

    rgb: Ws2812b
    usb.vbus -- drgb: M7 -- rrgb: Res(10) -- VRGB   // the lamp bears 5.3 V, USB may bring 5.5 V,
    VRGB -- crgb: Cap(4.7uF) -- GND                 // and a spark into the socket more than that
    rgb.VDD -- VRGB
    rgb.VSS -- GND
    mcu.pwm(colors) -- rgb.DIN
    V3V3 -- c1: Cap(100nF) -- GND
}
```

`use` names the packages whose types a file may write; every file, a package too, has its own list. Beside `device` may
stand `part`, `module`, `footprint`, `solid`, `gear`, `assembly`, `scenario`, `before`; in it parts, wires, `brief`, `net`,
`pair`, `sense`, `value`, `harness`, `board`, `enclosure`, `limits`, `safety`, `evolve`.

**Nets:**

```
net V3V3 3.3V                        // a supply; joining two different ones is an error
net VIN 8V..25V                      // a supply that varies, such as a battery
net GND ground                       // the first one is the ground of the device
net FGND ground                      // the ground of a side that stays apart
net F24 24V over FGND                // counts from that one
net LEVEL                            // a signal
net MOTOR 24V amps 10A               // carries 10 A for good
net PHASE_A amps 20A volts 30V       // a signal that reaches 30 V; `amps` comes first
pair USB_DP USB_DM 90ohm             // side by side, 90 ohm between them
pair TX_P TX_N 85ohm within 0.127mm  // one at most this much longer; 1.27 mm if omitted
sense amp.INP at shunt.A             // measures at this end of the shunt
```

- With a range, `check` looks at both ends; added capacitors and copper distances take the upper one, a scenario what the
  source in `harness` gives. `board.h` has no number for it.
- A device may have a side that an isolator, an optocoupler or a converter with two windings keeps apart. Its ground is a second
  `net .. ground`, and its supplies say `over FGND`, right behind their voltage or at the end. Without `over` a net counts from the first
  ground of the device, in a module from the first of that module. A ground from which no net counts that way has been forgotten and is
  an error (E022). What `over` a signal has follows from the parts on it; it may say so as well: `net SIGNAL over FGND`. `expect volts F24` and every
  other voltage are against the ground that the net counts from. `check` and `sim` know both sides, and a part that
  joins them without being made for it is an error (C086); `layout`, `fab`, `redteam` and `faults` refuse such a device (E085)
- At a port of a module a range is what it takes: `port vin 8V..30V` refuses a net of 12 V..36 V. A net with a range
  inside it has, behind a fuse, coil, diode or switch, what stands at the port.
- What follows from `amps` and `volts` stands in `report.md`, the formulas in docs/FAB.md. `fab` makes room for the
  current of the scenarios also without `amps` (F031).
- A wrong `pair` is an error from 480 Mbit/s on, a warning for USB of 12 Mbit/s, which needs none below 100 mm.
- `sense`: this copper goes to that pad and touches nothing else of the net (F024). Wire both pins with `--` as usual.

**What can end a wire:** a net; `part.PIN`; `part.port`, `part.port.role`; a part with one pin, `V3V3 -- tp: TestPoint`; a
part with a way through it (resistor, capacitor, switch, diode and LED from anode to cathode); a port of a module,
`module.port`; a function of a microcontroller.

**Microcontroller functions.** `mcu.i2c(bus)` asks for some I2C peripheral and calls it `bus`. Nihilo chooses fitting pins,
keeps them in `nihilo.lock` and tells the firmware in `board.h` (`BOARD_BUS`; `nihilo explain board.h`).

- Kinds are the interfaces below that the chip has, such as `out`, `in`, `pwm`, `adc`, `i2c`, `uart`.
- The same label is the same function. `mcu.in(key, pin: PC5)` fixes the pin of a role; one wired by name,
  `mcu.PD4 -- ..`, is taken.
- `tx` is at both ends where the microcontroller sends. Between two, `hub.uart(link) -- radio.uart(host)`, each `tx` leads
  to the other's `rx`.
- `pwm` outputs that have to share a timer share its frequency.

**`value usb.cout 22uF`** gives a part inside a module another value, `value bus.r_sda 2.2k` one that the compiler added.
What else is asked of it, such as its voltage, stays.

### Interfaces

The ports of parts and the functions of a microcontroller are of these kinds. One with several wires has a role for each, as in
`mcu.uart(serial).tx`; those in parentheses may be left out:

- chip and parts: `i2c` `sda scl`; `spi` `sck (mosi miso cs)`; `i2s` `bck ws (play record)`, to an amplifier, from a microphone; `half`
  `data`, one wire on which both sides send, as with servos
- chip and one part: `uart` `(tx rx cts rts)`; `can` `tx rx` to a transceiver; `usbfs` `dp dm` to a socket; `bridge` `uh (ul vh vl wh wl)`
  from a timer to a gate driver; `encoder` `a b (z)`; `step` `step (dir)`
- one pin: `in` and `out` `pin`; `pwm` `out`; `adc` `in`; `dac` `out`
- programmer and chip: `swio` `swio`; `swd` `swdio swclk`
- between parts: `canbus` `h l`; `rs485` `a b`; `phases` `u v w`; `usb` `vbus gnd (cc1 cc2 dp dm)`; `shaft` `shaft`, what turns together

Several parts share one `spi`, `i2s` or `half` like an `i2c`: `mcu.spi(bus) -- flash.spi`, `mcu.spi(bus) -- imu.spi`, `mcu.out(imu_cs) --
imu.CS`. A select line of the function itself, `BOARD_BUS_CS`, goes to the part that is wired first.
A display says nothing and a converter is told nothing: of `miso` and `mosi` one may lead nowhere in the whole device, and then takes no pin,
unless the source names one (`mcu.spi(bus, miso: PA6)`).

### Parts of a series

`Res`, `Cap` and many others stand for a series; what is in parentheses chooses from its catalog. `nihilo explain cap` lists the
values.

- Of the rows that match, those that bear the `ambient` of the device and 25 K more come first, or its `board-temperature` if that is higher: with
  `board-temperature 120C` a capacitor of 22 uF is one of X7R in a larger case instead of X5R. Those whose `lifecycle` is not `active` come last; then those
  stocked on the assembly line (`basic` is 1), then the first, which was the cheapest when the catalog was written. No row, no part: Nihilo does not invent components.
- Name a column to insist: `Cap(1uF, footprint: "0805")`, `Res(1k, mpn: "0603WAF1001T5E")`, or by the number alone `Schottky(mpn: "SS34")`.
  Without any `param` it is `Mosfet("AO3400A")`.

**For the firmware** an argument or its default, such as a `window` of 50% of a part named `light`, is `BOARD_LIGHT_WINDOW_PPM 500000` in
`board.h`: an integer in `OHMS` (or `MILLIOHMS`), `PICOFARADS`, `NANOHENRIES`, `MILLIVOLTS`, `MICROAMPS`, `MILLIWATTS`, `HERTZ`, `BAUD`,
`MICROSECONDS`, `MICROMETRES`, `MILLICELSIUS` or `PPM`; a number has no unit, or `MILLI` if it is not whole. Resistors and capacitors go
without a parameter: `BOARD_USB_RCC1_OHMS`. A microcontroller finds its own as `CHIP`, too: `mcu: Stm32g431cb(hse: 8MHz)` is `BOARD_CHIP_HSE_HERTZ 8000000`.

`note "The four screws press the board onto the plate, which cools it."` in a `device` or a `machine` is what whoever orders and builds it has to know and
no computation says. `order.md` has all of them, word for word, before its first step. As many as there is to say.

### Board

```
board {
    size 50mm x 38mm
    corner 2mm
    screws "M2.5" inset 3.5mm            // in every corner; or "M2", "M3"
    hole "M2.5" at 25mm 3.5mm            // a single one
    layers 2;  thickness 1.6mm           // 0.4, 0.6, 0.8, 1, 1.2, 1.6 or 2mm; 4 and 6 layers: 1.6mm
    heatsink bottom 30mm x 30mm at 25mm 20mm 4C/W through 0.5C/W weighs 40g of aluminium // or copper, steel; may be left out
    // or what the board is screwed to, behind air: `with` is the heat that it has of its own, as a motor does
    // heatsink bottom 56mm x 56mm at 38mm 38mm 4.5C/W gap 3mm on brass spacers 5.5mm with 7W    // or aluminium, steel, nylon
    copper 35um                          // 35 (1 oz), 70, 87.5, 122.5 or 157.5um
    color green;  finish hasl            // or leaded-hasl, enig
    test-points auto                     // for a jig that touches the solder side; `top`: the component side; `none`: no test points, no bare copper
    vias 2 near env.VSS                  // at least so many of its net beside the pads of this pin; the rest of the board stays as it is (F034)
    rules { track 0.2mm; power-track 0.4mm; clearance 0.2mm; via 0.6mm drill 0.3mm; edge 0.5mm }

    place usb.j edge bottom at 14mm      // or left, right, top; `at` runs along the edge
    place link edge right                // anywhere along it
    place oled at 25mm 23.6mm rot 180deg // exact
    place c1 near mcu.VDD within 2mm     // 3 mm if omitted
    place env away usb.ldo 12mm          // at least
    place rled bottom                    // on the solder side
    text "TX" near link.P2              // on the side of the part; at a pin with a hole on the component side, of a connector on its own
    text "Sentinel" at 8mm 9mm rot 90deg // its centre, on the component side
}
```

Coordinates are millimetres from the lower left corner, y up. Defaults: 50 x 40 mm with corners of 2 mm, two layers of
35 um, 1.6 mm, green, `hasl`. In place of `size` and `corner`:

```
board {
    circle 80mm
    screws "M3" circle 70mm count 4 from 45deg                // around the middle
    cutout circle 20mm                                        // in the middle, or `at 20mm 30mm`
    cutout 12mm x 3mm at 40mm 60mm corner 1.5mm rot 30deg     // corners of 0.5 mm if omitted
}
```

```
board {
    outline {                            // once around; the smallest coordinates are 0
        at 0mm 0mm corner 4mm            // rounded
        at 64mm 0mm
        at 64mm 26mm corner 6mm
        at 36mm 26mm corner 3mm          // points inwards: 0.5 mm at least
        at 28mm 56mm
        at 0mm 56mm
    }
}
```

- `edge left` is that side of the rectangle around it. On a round side a part stands as far in as its corners need, a
  socket ends at the chord as long as it is wide.
- Copper and parts keep away from a cut-out as from the edge.
- The only sensor with a `shaft` port stands in the middle of a circle, unless another `place` than `bottom` or an opening
  there moves it.

**`place`** gives a hint; several add up. The rest is placed by the compiler, displays upright if possible (F022).

- `place q2 at 0mm -34mm rot 90deg from q1` counts from the middle of `q1`, which has an `at`, and turns with it.
- `near` a pin is measured between centres of pads, `near` a part and `away` between the areas that parts need.
- A part with an `edge` in its footprint reaches through the edge; others stand just inside, their longer side along it.
- `place ntc feels q`: this thermometer is there for the heat of `q` (no P007).
- Behind a part the same words work: `c1: Cap(100nF) { near mcu.VDD within 2mm }`.

`servo: Mg90s { owned }` is there already: in no price or `cost` limit, listed apart, soldered by you; its `accessory` is
bought.

**`heatsink`** takes heat out of a side: the area that touches the board, its middle, the resistance to the air around the
device and, behind `through`, that of the pad between, thickness / (conductivity x area). `with 8W` adds heat of others. No
part stands there (P010). Order it yourself, with a pad that insulates.

**`magnet 6mm x 2.5mm N35 over enc gap 0.5mm..2mm`** is the one on the shaft above a chip, so far from the top of it; with `outside`
behind it, from the outside of the case. Its field is reckoned where the chip feels it (C076), and it stands in the list of what to
buy. It is round and magnetized across; with three lengths, `6mm x 6mm x 2.5mm`, a block whose poles are at the
ends of the first. The grades are `N35`, `N42`, `N45`, `N48` or `N52`.

**`body "18650 cell" 65mm x 18mm x 18mm at 30mm 20mm [rot 90deg] above 3mm [weighs 47g]`** is something that lies over the board and is
soldered to nothing: a cell, a motor, a weight. `at` is its middle, `above` its distance from the component side, `below` from the solder
side. Parts that are too high for it stand elsewhere, 0.3 mm of air belong between; it has room beside screws and within the walls
(C035, C077), the case becomes as high as it needs, and it counts in size, weight and picture. A cell that is a part of the
circuit as well weighs twice if both say it: leave `mass` out there.

**Layers.** `layers 4` has ground on the second and supplies on the third, `layers 6` two of ground and one for supplies.
`copper` is that of the outer two, 35 or 70 um; inside it is 15.2. Six need `finish enig`. `stackup "JLC04161H-3313"` is
another build, without the cheaper assembly service. docs/FAB.md lists them; C060 says what does not go together.

Solder mask: `green red yellow blue purple black white`; green with `hasl` is cheapest and allows the finest webs between
pads. More `rules` with defaults: `hole-to-hole 0.5mm`, `hole-clearance 0.2mm`, `mask-margin 0mm`, `part-gap 0.5mm` between
two parts, `silk-width 0.15mm`, `silk-text 1mm` (letter height). A `text` has ASCII and `µ Ω ° ±`.

### Enclosure, limits, search

```
enclosure { wall 2mm; gap 0.4mm; below 3mm; above 0.8mm; corner 3mm; material "PLA"; color "#2b2f36" }     // PLA, PETG, ABS or ASA

limits { quantity 50; cost 8USD; ambient -10C..50C; supply-current 60mA; size 60mm x 50mm x 25mm; mass 80g; board-temperature 70C; lasts 10h in too-hot }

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

**`enclosure`:** these are the defaults; without the block there is no case. `gap` is the air between board and wall, `below`
that under the board, `above` that over the tallest part. The board needs two screws.

- `ears 4.5mm [left right top bottom]`: ears on the floor with holes of that size; left and right if omitted
- `stands-out mcu`: may reach over the edge farther than the wall, as only sockets and buttons may otherwise. `gap 6mm`
  makes room inside. `limits size` counts it
- `opens rgb 8mm`, `opens screen 24mm x 13mm`: a larger opening above this one part than its package says, round ones by their
  diameter
- `text "MAX 5V" at 20mm 15mm [rot 90deg] [size 6mm] [on base]`: cut 0.4 mm deep into the outside of lid or base; its centre
  in the axes of the board, letters 5 mm high if omitted
- `text "RESET" beside sw [rot 90deg] [size 6mm] [on lid]`: the same as close to a button, a lamp or a socket as there is room, on the
  half of the case that the part looks at
- `stands on bottom`: the device is used standing on this side. A printed foot with a slot holds it, so deep that 15 degrees do not
  tip it over; no socket looks out there. `put X.stand` puts it into an assembly
- `feet 8mm x 2mm`: seats for four rubber feet that stick, width and thickness, in the corners of the floor of a case that lies
- `magnet 10mm x 2mm at 14mm 11mm [46mm 11mm ..] [on lid]`: seats for round magnets in base or lid, put in from inside
  before the board, behind 0.8 mm of plastic
- `door 50mm x 24mm at 30mm 20mm [on lid]`: a hole in base or lid and a plate that closes it, held by two screws beyond its
  longer ends; the message says which `below` they need

**`limits`:** without a word 5 pieces at 0 to 40 C and nothing else. `cost 8USD from 100` holds at 100 pieces, else at
`quantity`. `lasts 10h in too-hot` asks `sim` whether a full battery (`world/battery-pack`) lasts that long at the mean
current of that scenario; it may stand once for each.

**`evolve`** knows `cost`, `bom-lines`, `supply-current`, `current PART`, `peak-current PART`, `rise-time NET` and `ripple NET`, to
`minimize`, `maximize` or `require`.

### Outside world

Parts of class `harness` exist only in simulation and only inside `harness`, and what Nihilo chooses for the board does not depend on them. A motor, a servo, a battery or a cable that is
delivered with the device stands in the device itself, wired to the nets of its connector.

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

`UsbHost` offers 1.5 A, `UsbHost(500mA)` is the port of a computer, `UsbHost(3A)` a stronger charger; each switches off when
more is taken. `nihilo explain world` lists the others. What is in the air touches no wire:

```
harness {
    air: Wlan                   // an access point
    server: WlanServer          // `expect server "hello"`, `send server "1"`
    pc: WlanDoor                // the other way round, it calls the device: `set pc.called 1`, then as `server`
    broker: MqttBroker          // instead of it: `expect broker "room/climate 21.5"`, `send broker "topic text\n"`
}
```

### Modules

A module bundles parts, wiring and layout. It stands beside the `device`, or in a package:

```
module UsbInput {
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

A parameter may stand wherever the module writes an argument, even as the label of a function. `brief`, `net`, `pair`, `sense`, `value` and
`harness` work as in a device; `layout` holds only `place`. From outside: `usb: UsbInput(limit: 1A)`, `usb.vbus`, `usb.cable`, `usb.rcc1`.
docs/PACKAGES.md, "Parameters and catalogs", has the types of a `param`.

## Parts that carry load

A bracket, link or housing is a `solid` beside `device`; `nihilo solids` writes it to `build/solids` as STEP and STL.
What a filament printer makes and what lies better another way is there once more, in `print/`, turned as it goes onto the bed, and `print.md` says of each piece how many there
are, how it lies, with a picture, what it and its supports weigh and how long it takes. What bears a `load` stays as it is drawn, for layers are weaker across.
Supports leave marks. `down back z` in a solid says which side lies on the bed, here the one that looks against z, so that a side that people look at stays clean, whatever that takes.
`print/bed-1.3mf` and so on hold all pieces for one device, put together for a bed of 220 x 220 mm, one filament each; `--bed 256x256` for another.

```
solid Shoulder {
    material "6061"                  // PLA, PETG, ABS, ASA, TPU (95A, for soles and grips), PA12, 6061, 7075, 5052, 304 or DC01
    made milled                      // or sheet, or printed, the default
    color "#a0a0a0"

    box foot from 0mm 0mm 0mm to 60mm 40mm 8mm         // two corners
    box wall 8mm x 40mm x 60mm at 4mm 20mm 0mm         // or a size; it stands on its middle
    cylinder boss 30mm x 6mm at 8mm 20mm 36mm along x  // width across and length
    plate rib 6mm at 20mm 23mm 0mm along back y {      // an outline with a thickness
        point -18mm 0mm
        point 30mm 0mm
        point -18mm 20mm
    }
    cut plate slot 8mm { circle 6mm at 44mm 14mm; circle 6mm at 44mm 26mm }

    hole screws 5.5mm in foot.top through head 10mm depth 4mm at 54mm 6mm, 54mm 34mm
    hole bore 12mm in boss.top depth 14mm
    hole pins 3.2mm in wall.left through ring 4 across 36mm start 45deg at 20mm 36mm

    bevel lead-in 1mm bore.side boss.top
    round corners 4mm foot.right foot.front, foot.right foot.back

    hold foot.bottom                                   // what does not move
    load arm 300N along back z on bore.side            // each name is a load of its own
    load twist 5Nm along x on bore.side
}
```

**Place.** Prints lie with z up. `at X Y Z` is the middle of the underside, several places are several copies. `along x` lays a
form along x, `along back x` the other way, `turn z 30deg` turns it in place. An outline is seen from the top of the form: along
x, right is y and up z; along y, left is x and up z.

**Forms** are `box`, `cylinder`, `plate` and `turned` (an outline of radius and height turned round z); with `cut` before them
they take away. An outline is a list of `point X Y [round R]`, or the shortest line around `circle D [at X Y]`: two make a slot,
four a rounded plate.

**Holes** begin in a flat side of a form: `top`, `bottom`, of a box also `left`, `right` (low and high x), `front`, `back` (y). `at`
has the two numbers that the side leaves open, else it is the middle. `through` ends with the form (`M014`), `depth 10mm` goes on
into what lies behind. `head 10mm depth 4mm` sinks a screw, `cone 6mm` a countersunk one. `ring 6 across 48mm [start 30deg]` and
`grid 2 x 3 by 31mm x 20mm` repeat it around each place.

**Edges** are named by the two sides that meet: `round bend 3mm wall.right foot.top`, `bevel rim 1mm bore.side boss.top`. `side`
is all sides around: `foot.side foot.side` are the upright edges. Features are made in order: round first, then drill.

`thin window 0.6mm` after a cut called `window` allows a wall beside it as thin as that (`M006`).

**Sheet metal** is a flat `box` with flanges:

```
solid Clip {
    material "5052"; made sheet
    box base from 0mm 0mm 0mm to 60mm 40mm 2mm
    flange wall 30mm on base.right up
    flange tab 20mm on base.back down radius 3mm turn 45deg wide 20mm at 15mm
    hole screws 4mm in wall.top through at 10mm 18mm, 30mm 18mm
}
```

A flange bends by 90 degrees or `turn`. Its length counts from where the outer faces would meet; `radius` is inside, the thickness
of the sheet if omitted. It is as wide as the side, or `wide 20mm` in its middle or `at` a place, with a slot at each side of it. Its
sides are those it had while flat: `wall.back` is the free end, `wall.top` goes on from `base.top`; another flange can begin there.

**From a file.** `solid Trunk { file "skins/trunk.stl" in mm; material "PLA"; made printed; color "#f6e2a0" }` takes a form that another
program has drawn, named from the directory of `nihilo.toml` or of its package: STL, whose unit stands behind `in` (`mm`, `cm`, `m`, `inch`), or STEP
without. It stands wherever a solid may, and `fab` writes it out as it came in. Nothing is drilled, rounded or loaded on it; `thin file 0.6mm`
allows thin walls. `check` looks at it: `M016`. For the screws of an assembly its own holes get names: `hole feet 3.4mm from back z at 10mm 10mm 0mm,
-10mm 10mm 0mm depth 4mm`: where screws come from, or three numbers for that way, `from 0.67 0 -0.74`, where their heads sit, and how far the hole goes. `cone
6.4mm` at its end is for countersunk ones.

**Like another.** `solid Knee { like Servo; turn horn idle about z 36deg }`: `like` begins with all that a solid above it is, `turn` turns rings of holes about their
middle, such as those of a disc that stands turned. More forms and cuts may follow.

**Loads.** `load NAME` puts a force in `N` or a torque in `Nm` on one or more sides, `along [back]` x, y or z. Loads of one name act
together, others one at a time. `foot` alone is all its sides. `check` and `solids` say how many times the load it holds, for prints
also between layers (`M007` below twice), and in which direction it gives way: read that, a wrong direction passes as easily.

`hold screws with "M4" "8.8" into "6061" 8mm`: such screws sit in the holes `screws`, 8 mm deep in that material, without `into` in
nuts (`M008`). Classes: 8.8, 10.9, 12.9, A2-70. Sizes: "M2" to "M12".

`use gear/cycloid-mj5208` adds the solids and gears of a package. What is bought and sits in a solid brings the holes of its
`mount`: `motor: Motor { in wall.left at 20mm 36mm turn 45deg }`, called `motor.screws` and the like.

### Putting it together

A solid with `bought "bearing 61811-2Z" 81g` comes finished: draw it as far as others meet it. `0g` is right for what has its weight elsewhere, such as a board that is
a unit of the machine with a `mass` of its own. It counts as metal unless `material
"PETG"` or the like stands beside it. `assembly` puts solids together, in the order in which somebody does it:

```
solid Box {
    material "6061"; made milled
    box body 60mm x 60mm x 30mm
    hole room 40mm in body.top depth 20mm
    hole screws 3.3mm in body.top depth 12mm grid 2 x 2 by 48mm x 48mm // the drill for the thread
}
solid Bearing { bought "bush 20 x 40 x 20" 100g; cylinder rings 40mm x 20mm; cut cylinder bore 20mm x 20mm }
solid Lid {
    material "6061"; made milled
    box plate 60mm x 60mm x 6mm
    hole eye 30mm in plate.top through
    hole screws 4.5mm in plate.top through head 8mm depth 4.4mm grid 2 x 2 by 48mm x 48mm
}
assembly Hub {
    put Box
    put Bearing at 0mm 0mm 10mm
    put Lid at 0mm 0mm 30mm
    screws lid "M4" 12mm in Lid.screws
}
assembly Pair {
    put Hub as left
    put Hub as right at 80mm 0mm 0mm along x turn x 90deg on left.Box from x glued
}
```

`brief "left thigh"` in a solid or an assembly is what people call it: the page of the steps says that instead of its name. `nihilo solids --words words.zh.csv` writes that page in another
language too, `M020`.

**`put`** takes a solid or an assembly that stands above. `as` names it; `at`, `along` and `turn` place it like a form; `ring 8 across 99mm
start 11deg` puts eight; `on left.Box` measures from the axes of something that is there. It moves in from above, or `from x`, `from back
z`, or along any other way, `from 0.67 0 -0.74`. What goes in tilted is `swung y -8deg over -30mm 0mm 25mm`: it comes straight to where it stands turned by so much about a line along y
through that point of the assembly, and is then turned back into its place. `from y then z 8mm` goes round a corner: in along y, 8 mm above its place, and then down; there may be several, `from y then x 20mm then z 8mm`. On any other way it is `tilted`: of that only the end is looked at.
`glued` or `pressed` hold it without screws; `pressed 0.02mm` is how far each of its sides may stand in the other's.

**`screws`** fills every place of a hole, the head where it begins, or with `back` behind it at the other end: `screws lid "M4" 12mm
"10.9" in Lid.screws`, 8.8 if omitted. In a hole with a `cone` they are countersunk (ISO 10642, length with the head), else they have a
socket head (ISO 4762), or behind the length `button`, a low round one (ISO 7380-1), or `tapping`, a thread for plastic. A nut or an
insert is a solid that was bought.

**`out`** takes screws out again that held something for a while, such as those of a frame before the longer ones of its shell: `out rim`, or `out left.rim` for those of
an assembly that was put here. Their holes are free then, and they are bought all the same.

**`do`** is what hands do besides, and what it is done to: `do "Plug two cables into the servo." at servo`. Nothing of it is checked.

`check` and `solids` go through the steps: `M009` something is in the way, `M010` a screw is too long, too short, out of reach or
without a thread, `M011` nothing holds it. `solids` and `fab` write the steps, mass, inertia, and what to make and to buy, with a
picture of each step in `steps/`, and all of it in one page, `steps.html`. What comes is orange, screws are blue
and drawn before their holes, those that come out again red. A table says of each kind of screw how many there are and in which steps.

`skin Front Back shows Horn Foot` says that all the rest lies behind `Front` and `Back`, only `Horn` and `Foot` may look out; `check` measures
what does not (`M017`), and whether plugs, buttons, lamps and the like have an opening (`M018`) except those behind `hides`: `skin Front Back shows Horn
hides hub/led hub/usb.j`, in a device `hides led`. `openings 60mm` at its end if one is wider than 50 mm.

The device is put by its name: `put Lamp` closed, or its pieces `Lamp.board`, `Lamp.base`, `Lamp.lid`, `Lamp.buttons`, in the axes of
the board, z from its upper face: `put Foot at 20mm 15mm -11.6mm; put Lamp glued`. Only `solids` and `fab` go through this, with boxes for
its parts, without its screws, cables and mass.

### Gears

`gear` holds the numbers of a cycloidal gear, and solids take from it what has to fit:

```
gear Reducer {
    lobes 15                          // turns of the crank for one of the output
    rollers 8mm x 28mm across 80mm    // steel pins, one more than lobes, on a circle
    offset 1.5mm                      // from the axis to the middle of a disc
    discs 2 x 10mm gap 1mm            // gap below, between and above them
    bearing 25mm x 37mm x 7mm rated 4300N // in each disc; basic dynamic load rating
    outputs 8 x 6mm x 30mm across 54mm // steel pins that take the slow turning out
    screws 4 x 3.4mm across 16mm      // hold the crank together
    play 0.05mm                       // by which a disc is smaller all around
    torque 10Nm                       // that the output has to hold
    friction 0.1 drag 0.02Nm          // of discs on pins; what turns the crank without a load
}
solid Disc { material "PA12"; gear cam disc of Reducer }
solid Crank {
    material "6061"; made milled
    cylinder flange 34mm x 5mm
    gear drive crank of Reducer in flange.top
}
solid CrankCap { material "6061"; made milled; gear drive cap of Reducer }
solid Housing {
    material "PA12"
    cylinder body 100mm x 32mm
    gear reducer ring of Reducer in body.top
    hole motor 36mm in body.bottom depth 20mm
}
solid Output {
    material "6061"; made milled
    cylinder carrier 72mm x 12mm
    gear pins output of Reducer in carrier.top
}
```

`disc` is a whole disc, `ring` cuts room and roller seats into a housing, `crank` stands on what the motor turns, `cap` is its second
eccentric, `output` cuts the seats of the pins. The crank begins at the floor of the ring, the output lies on its rim; `at` and `turn`
move them. M004 refuses numbers that cannot turn. `check` tells the backlash, from `torque` how far the output gives way and how many
times that the discs hold, from `friction` the efficiency, from `rated` the life of the bearings.

## Scenarios

A scenario is a story and what must hold in it, beside the `device` or `machine`. `sim` runs all, `sim NAME --live` one by the clock on
the wall; `evolve` and `redteam` judge by them. This one only shows the words, no device keeps all its promises:

```
scenario too-hot for 4s {
    ambient 25C                                        // default
    at 1s set env.temperature 45C over 500ms           // a knob of a part
    at 2s press sw for 80ms                            // pulses its `pressed`; 100 ms if omitted
    at 2s pulse host.volts 0V for 5ms                  // and back
    at 3s send term "status\n"
    at 3s ambient 60C over 1s
    at 3.5s hang mcu                                   // its program stands

    expect volts V3V3 3.2V..3.4V from 400ms to 1.9s
    expect current mcu ..10mA from 1s to 2s
    expect temperature any ..85C from 1s               // of one part, or of all whose temperature is known
    expect frequency buzz 2.6kHz..2.8kHz from 1.8s to 2s
    expect busy ..2ms from 100ms                       // the program is never longer away from its rest
    expect pulses led 3..5                             // or exactly: `pulses led 4`
    expect lit oled 200.. by 3s                        // at some moment until then
    expect lit oled 0 to 90ms                          // all the time until then
    expect color rgb "#ff8000" by 1s
    expect term "ALARM" by 2s
    expect term never "ALARM" to 1s                    // and not before
    expect term "T=" from 1s to 2s                     // once in between
    expect term never "ERR"
    expect fault term "typed faster" by 2s             // else a fault fails the scenario
    expect oled "500 g" by 1s                          // it stands on the display
    expect oled always "g" from 2s to 3s               // at every look, every 10 ms
}
scenario loose for 4s {
    at 1s cut env.SDA for 5ms                          // its solder joint lets go
    at 2s {
        press sw
        expect term "ALARM" by 500ms                   // counted from the press
    }
}
```

Without `at` something happens at the beginning; `at 1s { press sw; send term "x" }` does several things. Nets are called by name, label
(`led`, `bus.sda`) or pin (`mcu.PD4`). A stimulus called `temperature` follows the ambient until it is set.

`at 3s air 5m/s` lets air go along the board from then on; `0m/s` is still air, the default. `air` is a word about the world, as `ambient` is:
the simulation does not feel it, the heat of the board does. Each stretch of a scenario
is judged with its own load in its own air, and what happens when the air stops wants a scenario, too (P016); docs/PHYSICS.md, "Moving air", says how.
Nobody computes whether the air is there: that is the word of the author, and it stands in the report and in `order.md`. A device with an
`enclosure` and the scenario of a machine cannot say it.

A window without `from` begins with the scenario, without `to` it ends with it. `lit` and `color` without a time mean its end.

What has to come of something stands beside it, and its times count from there: `at 3s { press sw; expect oled "on" by 2s }` waits from the press
on, until 5 s. What was there before does not count, and when the press moves, so does the promise. Without a `from` the window begins with the
press. In a machine it is the same.

- `volts NET 3V..4V`: against ground, all the time but for 1 ps (a supply 10 ps); 1 uV beside a limit is inside, or a thousandth of one
  below 1 mV
- `current PART ..10mA`: mean of what it draws from its supply; of a part with two ends all that flows through, both ways positive; else
  what flows through the first element of its model
- `temperature PART ..80C`, or `temperature any ..85C` for each part of which one is known: what its model tells (`tells temperature`), else
  the warmest air of the scenario and what the mean heat of the window makes of it by `theta-ja`, if it goes on for good, in still air whatever `air` says
- `busy ..2ms`, or `busy hub.mcu ..2ms` where there are several controllers: the longest time from one `hal_idle()`, sleep or `wfi` of its
  program to the next, as far as it lies in the window. What comes before the first rest does not count; a program that never rests breaks it
- `frequency NET 1kHz..2kHz`: half the edges divided by the window. This and `pulses` take a net with an input on it, and no `by`
- `pulses NET 3..5`: rising edges as an input on the net sees them; none while its part has no supply, so expect that, too.
  Of a coloured light or a display, `pulses rgb 3..5 from 1s to 3s`, it is how often it was dark at one look and lit at the next, 10 ms later: a
  light that blinks. What is on for less may be missed. A plain LED just shines while current flows: name the net that switches it

- `lit PART 200..`: pixels that are not black, every 10 ms; a light such as `led/ws2812b` has one
- `color PART "#200000".."#ff1010"`: every pixel lies between the two in red, green and blue
- `PART "text"` of a terminal: what its model shows (`nh_console`) ends so in the window; it may span lines, `"ready\r\nT=2"`
- `DISPLAY "text"`: it stands there in one line and size, any place and two colours, also turned, every 10 ms. The sign of `OLED_DEGREE`
  is `°`. `sim` lists what was read
- `DISPLAY always "text"`: it stands there at each look of the window
- `PART never "text"`: it does not come, or never stands there
- `DISPLAY shows "file.png"`, `.. shows "file.png" ..20`, such as `expect oled shows "test/busy.png" ..20 by 3s`: what it shows is this picture, or
  differs from it in so many points at most, every 10 ms; without a time at the end, `from 3s to 9s` at each look. The file is a PNG of the project
  with one point for each of the display and none that is transparent (E072); where the package of the display says its `screen`, as `sim --frames`
  writes it will do, which enlarges small ones. On a display without colours a point is lit or not, and lit are, on the glass as in the file, those
  brighter than half of the brightest, of red, green and blue the brightest counting. On one with colours a point differs when red, green or blue is
  more than a tenth of the full scale off, once the brightest point of the display is made as bright as that of the picture: a display may be dimmed.
  One that was never on shows no picture, not even a black one. `sim` says how many points differ and in which rectangle, and writes below `build/sim`
  what was shown (`..-seen.png`, as large as the file has to be) and where it differs (`..-differs.png`, four times as large). What is right somebody
  has to say: look at `..-seen.png` before you make it the promise
- `fault PART "text"`: its model reports such a fault, or any without a text, for the first time; from the window on it fails nothing

`hang mcu` stops program and interrupts until a reset; timers, converters and watchdogs go on.
`cut co2.SDA` breaks the joint of one pin for good, `cut co2.SDA for 5ms` for so long: a solder joint that lets go, a contact that comes loose. What is plugged into a contact goes with it. `volts co2.SDA` is that of the net which the pin leaves.
`sim` and `fab` play such a scenario in a program of its own, and `lasts` cannot name it; attacks, `faults`, `evolve` and the live page go by the others (S052). At the switching pin of a converter each pulse
has to be computed then, which takes long. When the joint closes again at another voltage, a large current may flow for a moment, as in a real one.

A socket takes one cable. Where several go into one USB socket, such as those of a computer and of a charger, the first that the source names is
in at the start and the others are not: `set host.connected 0` takes the one out, and `set charger.connected 1` puts the other one in.

`at 0s fill mem "test/calibration.bin"` puts a file of the project into a memory on the board, from address 0 on, as if it had been written
before soldering; in a machine `fill hub/mem ..` takes a file of the machine. It works with `memory/i2c-memory`, `memory/spi-flash` and any part
on the board whose model has a `.console`. More than the memory holds is a fault.

**A terminal feeds the device** through its serial input while the supply is unplugged, as on the bench: the supply stops at some 2 V,
and a USB-C source that sees more than 0.8 V does not switch on. 4.7 k in that line and 3.3 k from the 3.3 V supply to ground cure it, as
in `Sentinel`. To start from nothing pull both: `at 1s set host.connected 0`, `at 1s set term.connected 0`.

`before` is what several scenarios begin with, as if it were written in each:

```
before calibrated {
    at 3s set cell.load 500g
    expect scale "calibrated" by 6s
}
scenario weighs for 8s {
    before calibrated
    at 6s set cell.load 200g
}
```

Up to 64 devices at once, counted from 0:

```
scenario relay for 3s {
    nodes 3 chain term          // what node k sends from `term`, node k+1 receives there
    at 1s node 0 press sw
    expect node 2 term "T=" by 2s
}
```

`judge` in a scenario makes it the one by which `redteam` tells harm (R008). Take a short one in which the device does what can become
dangerous: every attack plays it from its beginning.

`once in 10min "the arm has to be lifted by hand before it can fall again"` in a scenario says that it happens so often at most, and why. Without
it a scenario counts as if it went on for good, one of less than a second as if it came once a second. With it its heat is spread over that
time, on top of the usual one, and `fab` looks whether the board bears it once as long as it lasts (P001). It changes nothing else: volts,
currents, levels and tracks are judged as ever. No program can know such a thing: `check` and the report list it, with the faults that `exclude`
leaves out, under what the designer answers for. A scenario of a machine does not have it.

Devices of other pieces (`differs`, tolerances) are played through the other scenarios as well. **What a scenario sets itself stays as it
says**, for it is about that piece; whatever it does not set takes every value that its package names, also in a scenario in which the world
outside is already at fault. Then both have to be borne at once. Who does not promise that sets the usual value there, and the
scenario says for which piece it holds: `set disc.slot 0.5`. A stimulus without `differs` is an event: it is attacked beside the usual
scenario alone, and of two that set the same thing the later one counts.

Where a cell hangs on a plug, or a connector lies on its net, a supply for 9 V or 12 V fits as well, and `redteam` plugs it in. In a holder that
has the net for itself only a cell fits: it is put in the wrong way round, where its holder allows that, and no other voltage is tried.

## When a part breaks

**Safety.** `safety`, at most once in a device, is what has to hold with any one part of it broken:

```
safety {
    volts VSERVO -1V..16V                       // always: in every scenario, from beginning to end
    volts V5 4.5V.. within 50ms                 // but for 50 ms at a stretch: every net begins at 0 V
    volts TORQUE ..-1.2V mean of 27ms           // not each moment counts, but the mean of the last 27 ms, 1 ms to 1 s
    current motor ..2A                          // mean of 10 ms
    temperature any ..150C                      // every part whose temperature is known
    when set estop.closed 0 {                   // from this act on, until the scenario ends or undoes it
        volts VSERVO ..4V within 100ms
    }
    told by pc, red                             // of all that speaks, shines or sounds only these count
    accidents shorted, reversed                 // scenarios in which the world outside is at fault
    exclude rtop half, q.G open "why it cannot happen here"
    second-fault after start                    // a hidden fault that makes the next one dangerous is an error
}
```

A line is `volts NET`, `current PART`, `frequency NET` or `temperature PART`, measured as by `expect`. A temperature needs `rating {
theta-ja .. }` or `tells temperature` in the package. The act of `when` is written as in a scenario; what breaks while its promise holds
has the time after `within` again. A mean is taken only of what comes after that time.

`nihilo faults` breaks each part in each way at a few moments of every scenario: promises that fall (H003), faults of which nobody is
told until a second one is dangerous (H004), all in `build/faults/faults.md`. `nihilo faults "q always-on"` plays one, `nihilo faults q` those
of a part, `--list` names them, `--rounds 1` takes the first moment. `nihilo redteam mad` tries firmware gone mad (R021).

`nihilo redteam` also says what terminals and displays had to say that they never say undisturbed: "wall said `MAGNET` in 22 of 48". That
is no error, for no promise tells whether it is right; it is for you to nod at or not. With the name of an attack it says for each one what
came and on which line it ended. Lines that differ only in numbers count as the same, and a display is read only if a scenario expects a
text of it.

In a machine a part is called `unit/part`, in a machine that stands in another `row2/m7/U3`, in scenarios as in faults, attacks and reports. There `nihilo faults` breaks the
parts of each kind of board once, however many units are such a board; `nihilo faults tip1/q` and `nihilo redteam "tip1/esd"` ask one of them, `tip1` alone means all of its
board. `nihilo redteam` without a name attacks the machine itself, and says what the package of each board tells of the attacks on that.

`exclude` takes the path of a part for all its faults, or one of them; it is played last and reported:

- elements: `open`, `short`, `half`, `double`, `always-on`, `through`, `off`, `low`, `high`, `stays-open`, `stays-closed`
- pins: `q.G open`, `u.P1 to u.P2`; a stimulus: `x stuck at 1`
- whole parts: `unplugged`, `silent`, `keeps`, `hangs`, `stands-still`, `restarts`, `slow`, `fast`, `jammed`, `free`, `dead`

## Machines

A machine is devices on bodies that joints hold together, with cables between them. Work on each device alone with `nihilo -C hub ..`.
`nihilo init --from lever` writes a small machine, `--from gripper` one with a motor, `--from arm` one with three, `--from walker` one that walks on two legs.

```
use hub boards/joint              // devices, by their directory

machine Arm {
    brief "One joint of an arm"
    note "Two people lift it onto its base."

    link base { box 100mm x 100mm x 60mm; material aluminium }
    link upper {
        cylinder 40mm x 200mm             // diameter and height
        box 60mm x 40mm x 5mm at 0mm 0mm 200mm turn z 45deg
        mass 640g
    }

    joint shoulder from base to upper {
        hinge y
        at 0mm 0mm 60mm
        range -90deg..90deg
        speed 60rpm;  torque 20Nm         // the most it may ever do
        friction 0.1Nm;  damping 0.02Nms/rad
        drive drive1/motor.SHAFT ratio 15 efficiency 85% stiffness 500Nm/rad backlash 0.2deg
        safe brake
    }

    hub: Hub { on base at 0mm 0mm 10mm }
    drive1: Joint24(NODE: 1) { on upper at 0mm 0mm 20mm turn x 90deg; mass 180g; without bench }

    cable trunk from hub/j_out to drive1/j_in {
        length 400mm
        section 0.5mm2                    // or gauge 20, by AWG
        bought "2 x 1.5 + 2 x 0.5" 0.9USD // what it is cut from, and what a metre costs, for the sum of `fab`
        over shoulder                     // joints that bend or twist it: `over pan tilt`
        wire VIN to VIN section 1.5mm2
        wire GND to GND section 1.5mm2
        wire CANH to CANH
        wire CANL to CANL
    }

    stop estop { press hub/estop; cuts hub/VSERVO 0V..1V; within 50ms }

    limits { cable-drop 3%; ambient 10C..40C; mass 2kg; quantity 1 }
}
```

**Units.** `drive1: Joint24(NODE: 1)` is one use of the device whose source says `device Joint24`. In parentheses stand macros for its
firmware: numbers, words, texts. What is in it is called `drive1/q3`, `hub/V3V3`.

- `on` places it on a link by the middle of the underside of its board; `mass` is its weight there. If the assembly of the link has a solid for the board, one that is `bought "main board" 90g`,
  the unit says `stand-in Board` instead: weight and step of assembly are that solid's, and what is around the board is held against the board, not against the solid.
- `held by Cradle "Slide it into the two rails until it stops."` says what keeps the board in its place where it has no screws: a solid in the body of the link, and what is done for it. The wiring sheet
  says so to whoever builds the machine; without it the sheet says that nobody has said what holds the board. Whether the rails hold it is not computed.
- `without bench` leaves out a part of its `harness`. `with weight` says that it belongs to the machine as well, such as what hangs on a shaft: then J007 does not ask. `with fan(inertia: 0)` gives it other parameters in this unit alone, such as a wheel that is a link of the machine and has its inertia there. `set end.position 1` sets a switch before every scenario; a termination counts
  only if its switch is on.
- `late 60ms`, of a device with a camera (a part with a `lens`): how long a picture takes from the glass to whoever looks, for all that lies between, at most 2 s. Its maker does not know your
  cable and computer, so measure it or say that it is an estimate. A program that looks by the wire of `nihilo dev` gets its pictures so much later ([DEV.md](DEV.md), "Cameras"); `expect eye sees ..` asks what stands before the glass now.
- A motor or a bought servo belongs to the device that it is wired to, `off-board` or in the `harness`, its weight to a link or unit. It
  turns a joint if its package has a `port` with a `shaft`.

**A machine in a machine.** `use` takes the directory of a machine, too: a cabinet of twenty boards, a line of ten cabinets.

```
use cabinet
machine Line {
    link floor { box 9000mm x 1000mm x 100mm; mass 900kg }
    repeat n 1..10 {
        cabinet$n: Cabinet { on floor at $n*800mm-4400mm 0mm 100mm; without feed/bench; set pump/address.number $n }
    }
    cable main from cabinet1/feed/out to cabinet2/feed/in { length 2m; section 4mm2 }
}
```

What is in it has one more stroke in its name, `cabinet3/pump`, its parts `cabinet3/pump/q3`, and that is how cables, stops and scenarios name it. `on` holds
the link of it on which all others hang, and it may stand on a link of another one: `grip: Gripper { on arm/hand at .. }`; `without`, `with` and `set` are those of a unit and count instead of what stands in its own source. Its links, joints, cables, stops and
buses become part of the machine around it, so `check` holds every rule on every level; weight, currents, metres of cable and the price of the parts are those of all, and `check`
adds up units, weight, cable and parts of each inner machine besides, and the current that it takes from outside at each voltage (`levels` and `takes` with `--json`). Its
scenarios stay where they are. `commands` is that of the outermost machine. Of its `limits` `mass` counts for itself, `ambient` has to cover that of the machine around it (J044), `cable-drop` counts where the supply comes into it and behind (J006), and `quantity` is that of the outermost. `fed pump/V24` says in the inner machine that this supply comes from outside, so that it can be checked alone, too.

**Links** do not bend. `box` and `cylinder` stand on their middle, up along z. With a `material` they are full: `aluminium`, `steel`,
`PLA`, `PETG`, `ABS`, `ASA`. A `mass` counts instead, spread evenly. Measured values need no shapes: `mass 640g; centre 0mm 0mm 90mm;
inertia 1.2e-3kgm2 1.2e-3kgm2 2e-4kgm2`, about the centre, xx yy zz [xy xz yz].

`solid`, `gear` and `assembly` may stand beside the `machine` or come with `use link/arm-mj5208`. `body Base` in a link names the solid or
assembly that it is, `body Arm` in the machine the assembly of the whole, with all joints at 0. `mass from body` instead of numbers takes mass, centre and
inertia from these solids, whatever they become; `mass from body and 12g` adds screws and wires, spread as the body is, or in one place, `and 12g at 0mm 0mm 30mm`. A board that is a unit with a
`mass` of its own is `bought "main board" 0g` there. `nihilo solids` then writes `machine.step`
and `machine.md`: what to make, to buy and to do; `check` compares mass and inertia (J018, J019). For whoever draws a skin around it, `bones/` has the parts
of every link, the room that it sweeps while its joint moves, and in `bones.json` joints, rods, boxes and openings.

**Joints** make a tree of links; the one that no joint goes `to` stands still, z up. In a machine that walks nothing holds it:

```
loose at 0mm 0mm 170mm                // where that link is when a scenario begins, over the ground at z = 0
ground friction 0.8                   // `stiffness 20kN/m` of each pad: if omitted, the whole weight sinks 1 mm into one
link foot { mass 30g; ..; pad 5mm at 50mm 25mm -28mm; pad 5mm at 50mm -25mm -28mm; .. }
```

A `pad` is a ball by its radius and its middle. Only pads meet the ground, everything else goes through it.

**What stands around the machine** belongs to none: it is not weighed, not bought and not in `machine.step`. Nothing moves it, unless it is `loose`: then it falls, slides, tips over and can be gripped.

```
scene {
    friction 0.6                                                    // of the pads, if the machine has no `ground`; `stiffness 20kN/m` as there
    link table { box 600mm x 400mm x 20mm; at 300mm 0mm 190mm }     // in the world, in which the base stands, or the ground is z = 0
    link step  { box 300mm x 600mm x 150mm; at 900mm 0mm 0mm turn z 30deg }
    link cup   { cylinder 70mm x 95mm; mass 120g; loose at 250mm 100mm 210mm; color "#2b5fb0" }   // where it is when a scenario begins
    friction cup 0.4                                                // of the cup with everything
    friction finger cup 0.9                                         // of one pair, before all others
    light 200lx                                                     // for the cameras; 300 lx if nothing is said, an estimate for a lit room
}
```

`light` falls on all that stands there, and a camera whose package knows what light does to it makes pictures of it that scatter the more the darker it is ([DEV.md](DEV.md), "Cameras").

Boxes and cylinders hold up the pads of the machine; a link without a pad goes through them (J045), and `sim` says when (J026). `check` tells from which angle on one joint alone gets there (J028). A
camera can be expected to see it, and does not see through it. `film.html` shows it, in the `color` of each link if it has one. What is `loose` may look
like a `solid`: `link cup { body Cup; cylinder 70mm x 95mm; mass 120g; loose at .. }`. That is only for the eye: fingers meet the cylinder, so draw the solid as large as that. It is nothing to make or buy, and `solids` leaves it out. The scene of a machine that stands within another one stays where it is.

- Something `loose` has a `mass`, or a `material` if it is full, and may have `centre` and `inertia` as a link has. Its shapes stand on its origin, so on a table whose top is at 210 mm it is `loose at .. 210mm`,
  and `turn` may follow. Begin it on something (J046) and in nothing (J047).
- It needs no `pad`: it touches with its corners, a cylinder with eight on each rim, and is touched by the pads of links all over.
- `friction` of a pair counts before that of one thing with everything, and of two of those the lesser; whoever has neither takes `friction 0.6` of the scene or of the `ground`. `ground` can be one of a pair.

- `hinge`, `slide` or `fixed`, about `x`, `y`, `z` or three numbers in the frame of the child. `at` and `turn` place the child in the
  parent at 0; `turn z 90deg` may stand several times.
- One that moves has a `range`, or is a hinge that is `endless`.
- `ratio 15` are 15 turns of the shaft for one of the joint, `ratio -15` the other way round, as behind a cycloidal gear whose ring stands
  still. The blow of a joint that hits something depends on `stiffness`.
- `zero -3deg` behind the shaft of a `drive`: how the two are put together. The shaft stands there when the joint is at 0, counted from where
  its part counts from: a servo with `angle: 40` then believes to be at 37 degrees. If omitted, both are at 0 together.
- `turns drive1/enc.SHAFT` names a shaft that goes along with the joint and does not move it, such as that of a sensor behind the gear: it sees the joint
  itself, with what the gear bends and its play. `ratio -1` if it turns against the joint, `lead 8mm` on a slide, `zero 20deg` where it stands when the joint is at 0. What it takes to turn it is
  left out. Here it has the angle of the joint, whatever its own device does on the bench.
- `over shoulder` behind a `drive` whose motor is not on the link that carries the joint: its belt runs over the shoulder, on a pulley that turns freely there,
  and whatever the shoulder does turns the shaft as well, as much as the driven joint would. `by 0.5` if the pulleys make it half as much. It may stand twice. The axes are parallel, the
  motor sits on a link before these joints (J051), and a belt gives: say its `stiffness`.
- A slide has `force 200N` for `torque`, `lead 8mm` a turn for `ratio`, friction in N, damping in Ns/m, stiffness in N/m.
- `safe` says what a joint with a `drive` does without orders or supply or after a fault: `safe coast` turns freely, `safe damp` is slowed
  by the shorted motor, `safe hold` keeps its place and needs supply, `safe brake` has a brake.

`check` holds `torque` or `force` against the weight in the hardest pose. `nihilo motion` tells it and writes MJCF and URDF to
`build/motion`: there each drive has a motor that gives up to the `torque` of its joint, with the dry friction and damping that the package of
the motor says.

**Rods** close a chain of links, as at an ankle that two motors in the shank move:

```
joint crank from shank to crank { hinge y; at 0mm 30mm 200mm; range -60deg..60deg; drive left/motor.SHAFT ratio 10 backlash 0deg; safe damp }
joint pitch from shank to foot  { hinge y; range -50deg..30deg }        // no `drive`: the rod moves it
rod left from crank at 40mm 0mm 0mm to foot at 40mm 30mm 0mm { round 5mm; material 7075; force 1.5kN }
```

A rod has a ball at each end, `at` in the frame of its link, and turns about itself as it likes. Its length is not written: it is the distance of its ends while all joints are at 0.
`round` and `material`, one of those of a `solid`, say how much it gives and weighs; `stiffness 2MN/m` and `mass 12g` count instead, with the ball ends. Half of its weight goes with each
end. `force` is what it bears, drawn or pushed. Links and joints still make a tree, and a rod that holds nothing that moves is a mistake (J050). Play in the balls, how far
they tilt, and what the rod hits are left out. `expect rod left -200N..900N from 1s` in a scenario, or `.. by 2s`, holds what draws at it against a range, less than 0 where it is pushed. A `pose` in a scenario puts the joints that have one there, and the others follow: those without a `drive` first, those with one
only if they must (J048). `check` says what a rod bears under the weight, and a scenario that asks more of it than its `force` fails (J049). The motors hold that weight through it. `examples/two-legs/ankles` has four of them.

**Cables** join two connectors. Without any `wire` contacts of the same name are joined, except `no-connect`.

Wires may also be soldered into holes: a part of class `test-point` whose pads have a `drill` each. If the holes of one end belong to several parts, all of them are named, and a contact by its part:

```
cable power from grip/wires to drive/bat_p drive/bat_m {
    length 80mm; section 1.3mm2
    wire MOTP to bat_p                // or bat_p.P: the part has one contact only
    wire MOTM to bat_m
}
```

`cut power.bat_p` cuts one of them. The pages say solder instead of plug, and which wire goes into which hole. Several cables may end at one part, but only one wire in a hole (J001).

**Buses:** `check` works out how much of the time is taken.

```
bus joints on hub/CANH {                  // any wire of the bus
    rate 1MHz;  fast 5MHz                 // classic CAN without `fast`
    frames 12 of 16 bytes every 2ms
    frames 6 of 8 bytes every 100ms
    load 70%                              // 80% if omitted
}
```

A CAN frame counts with an identifier of 11 bits and the worst stuffing; more than 8 bytes, or `fast`, make it CAN FD. On RS-485 and
serial lines of one wire a byte is ten bits. Pauses are not counted.

**Stops** are chains of hardware: `press` what is pressed, `cuts` a net and the range in which nothing moves any more (several lines all
hold), `within` the time for it. 24 V for motors that do nothing below 5 V are `0V..5V`; `..1V` without a lower end is -1 V to 1 V. `check`
searches the circuit for a way that keeps such a net alive after the press, whatever firmware does, with every pin of a controller at its
worst. It finds one (J020), it finds none and says on what that rests (J021), or it cannot rule a small one out (J024). That is a search in
a drawing, no certificate: somebody who knows safety has to look at the machine.

**Scenarios of a machine** have the unit in front of names, no `node`, no `judge` and no `once`. `ambient`, `before`, `set`, `pulse`, `press`, `send`,
`fill` and `hang` are those of a device; the rest is about what moves:

```
scenario reach for 3s {
    ambient 25C
    pose shoulder 45deg                   // at the beginning
    send hub/term "go 30\n"
    at 1s { block shoulder for 200ms; cut trunk.CANH for 5ms }
    at 1.5s load shoulder -2Nm            // from outside, until something else is said
    at 1.6s push upper 0N 0N -20N at 0mm 0mm 200mm for 300ms
    at 2s stop estop
    expect hub/term "ready" by 100ms
    expect angle shoulder 28deg..32deg by 1s
    expect speed shoulder -90deg/s..90deg/s   // or rpm
    expect torque shoulder ..20Nm from 1s to 2s
    expect volts hub/VSERVO ..1V from 2.1s
    expect rest by 2.5s                   // or `from 2.5s`: it stands from then on
}
```

- `go shoulder 80deg elbow 20deg` orders joints to places, where they arrive together; the others stay where they were told to be. In the machine
  `commands hub/pc "go {shoulder} {elbow}\n"` says which board hears it and in which words: degrees, or millimetres of a slide. It gets that line, and whoever
  writes `send hub/pc "go 80 20\n"` has ordered the same. A machine whose joints have no `drive` in the source yet needs no `commands`. There `follow "gait.csv"` leads all joints along a way
  as `nihilo motion --play` takes it, and `stop` without a name takes the power from all of them.
- `block` holds a joint until `release`, or `for` some time, as firmly as a wall: the blow depends on the `stiffness` behind `drive`, without
  one it is that of steel on steel. `push` acts on a point of a link, in directions of the base or of the ground, without `at` on
  its centre. `cut trunk` cuts the whole cable.
- `pinch window 4mm before 0deg at 0mm 380mm 0mm stiffness 10N/mm` puts something into the gap that closes when the joint gets to 0deg: 4 mm
  thick, at that point of the link that the joint moves, in its frame; a slide needs no `at`. `expect pinch window ..150N` judges how hard the link presses on it. It is a spring
  without a loss, so the blow counts in full and depends on `stiffness`: take that of the instrument that would measure. It lies between the link and what carries it, on the
  side of the gap that is open. If the joint had closed too far for it or never came to it, J042 says so. `film.html` does not show it.
- `angle`, `speed` and `torque`, of a slide `position`, `speed` and `force`, hold all the time without `by`. `rest [JOINT]`: slower than
  1 mrad/s or 1 mm/s from then on. `speed` and `torque` that a joint states hold in every scenario (J027).
- `height`, `ahead`, `aside` of a link are z, x and y of its origin in the world, `tilt` the angle between its z axis and upright:
  `expect height trunk 150mm..`, `expect tilt trunk ..15deg from 1s`, `expect ahead trunk 300mm.. by 8s`.
- `expect temperature tip/mcu ..90C` lays out its board and tells how hot the part gets if the scenario goes on for good.
- `expect eye sees cup by 2s`, or `from 1s to 2s`, and `head/eye` for one of several cameras of a unit: the middle of that link, of the machine or of its `scene`, is in the picture of the camera, a part with a `lens`, and nothing stands on the straight way from its glass
  to there. The middle is that of the box around the link. The link that carries the camera is left out of this: what of it stands in the picture is there at all times, and `check` tells it (M021).
- `place cup at 260mm -80mm 210mm turn z 30deg` puts something `loose` elsewhere before the scenario begins. `push cup 1N 0N 0N at 0mm 0mm 95mm for 400ms` pushes it, as a link.
- `expect finger touches cup by 2s`, `expect finger touches cup 2N..15N from 2s to 4s`, `expect cup never touches ground`: whether the two press on each other, and with how much across the face, all
  points together. From the start means 20 ms later, when what begins on a table has settled there. Two links of the machine never do: they go through each other, and `sim` says so by itself (J026).
- `height`, `tilt`, `ahead` and `aside` are known of what is `loose` too: `expect height cup 300mm.. from 4s`, `expect tilt cup ..5deg`.
- What nothing can judge makes a scenario `NOT JUDGED`.

`sim` writes `build/sim/SCENARIO/motion.csv`, angles in radians; `--wave tip/V5` records a net; `--frames` writes the film of each
scenario, `film.html` beside it, with the links as the solids of their `body` and rods from ball to ball. The camera goes along with a machine that goes away. `nihilo motion --play way.csv` does that with a way that
something else has worked out, such as a gait, and says what hits what on it (J026, J041): `time` in s, `JOINT.angle` in rad or
`JOINT.position` in m, and for a base that moves `base.x`, `y`, `z` in m and `base.qw`, `qx`, `qy`, `qz`. `redteam` cuts and opens cables, holds
joints and presses each stop while a joint is at its fastest (R003, R015, R016, R017), and lets firmware go mad after each stop (J025).
Of a machine with several boards `nihilo solids` and `fab` write three pages to be printed: `labels.html`, a label for each board with its name, its place, what is
set on it and which cable goes where; `wiring.html`, a picture of who is joined to whom, of a long line only the ends, and the steps for boards and cables;
`record.html`, an empty line for each board to be signed. `--words words.zh.csv` writes them in another language as well (M020).
`fab` packs all devices with `units.csv`, `cables.csv`, `cable-kinds.csv`, `purchase.csv` for the `quantity` of machines, and `order.md`.

`nihilo sim` answers for a machine of any size. Where all boards together would have more than 20 s to play in a scenario that orders joints about, minutes on four cores, or where the joints have no
boards yet, it moves the machine with joints of a few numbers each (`joints.toml`, `nihilo explain B010`) and then plays in full, with circuit and firmware, the second in which one joint of each kind
got closest to what its motor may give, to what its gear bears and to its highest speed (B012). The board that leads the joints it plays from beginning to end, with joints of a few numbers. The scenario passes if those pass, nothing hits anything and what it expects of angles
and of how it stands holds with room to spare; what such a run cannot tell is named, and the verdict is `NOT JUDGED` (S049). `--whole` plays every board in full, however long that takes.

`nihilo view --page` writes `build/page.html`, the machine to touch, one file that needs nothing else: it keeps pace with the clock, one pulls at it, sends joints somewhere, plays the scenarios that order joints
by `go`, `follow` or the line of `commands`, and presses the emergency stop. Each joint is a few numbers there, and `joints.toml` says how they are ordered about (`nihilo explain B010`), so that it proves nothing;
a joint that is asked for more than its numbers were made for is named. Without that file one can put the joints somewhere, and nothing moves by itself. `nihilo dev` serves the same page with the machine in full behind it.
`words.zh.csv` beside `nihilo.toml` puts the names of the source on it in another language (M020); `--words` says which one where there are several. Whoever has no clang that compiles for WebAssembly gets the page without that simulation, and a warning (T010). The page of a device can be opened while its
board is still being laid out: it finds the next one beside it, `build/page-stand.svg` says by its size which that is, and takes its place by itself as soon as no hand is on it. Tab and view stay, a simulation begins anew.

## The page

`nihilo view` and `nihilo dev` arrange their page themselves. Whoever wants it otherwise writes `view.toml` beside `nihilo.toml`; nothing in it is needed, and the button beside the tabs of `nihilo dev` opens
a mode in which one arranges the page by hand and saves the same file.

```toml
tabs = ["Cockpit", "board", "heat"]   # in this order; all others stand under "More"
theme = "dark"                        # or "light"; without it that of the system
background = "#20242a"
ground = false                        # no lines and no shadow below it

[[panel]]
name = { en = "Cockpit", zh = "驾驶舱" }  # or one name for all: "Cockpit"
show = [
    "sw.pressed",                     # what it is the page knows: a button, a slider, a joint, a terminal
    "volts V5",                       # a curve
    { id = "current usb", as = "number", name = "Input" },
]

[[look]]                              # the page begins with the first one
name = "Front"
turn = 0                              # degrees around the vertical
tilt = 20                             # 0 from the side, 90 straight from above
near = 0.8                            # 1 shows all of it, 0.5 is twice as near
apart = 0                             # 1 taken apart
```

- **`tabs`**: the sheets `run`, `plots`, `explode`, `parts`, `signals`, `board`, `heat`, `checks` and `played`, and panels of one's own by their names. One that has nothing to show is not there.
- **`panel`**: what stands below each other in a sheet of one's own. `as` is for curves only: `"curve"`, as without it, or `"number"`.
- **`look`**: where one looks from. The page begins with the first one; where there are several, a list leads to each.

Things are called after the source, here for a button `sw`, a supply `host`, a net `V5` and a joint `elbow`:

| what | its name |
|---|---|
| what one presses and turns | `sw.pressed`, `host.connected`, `host.volts`, `env.temperature`: the same as after `set` in a scenario, and `sw.pressed` for its button; of a machine the joint, `elbow`, and `stop estop` |
| what shines and sounds, and terminals | the part: `oled`, `dled`, `buzzer.bz`, `term` |
| curves of a device | `volts V5` and `current host.mains` |
| curves of a joint | `angle elbow`, or `position` if it slides, `speed`, `torque` or `force`, `load`, `warming`, `supply` |

A part or net of a board in a machine has the name of its unit before it: `hub/sw.pressed`, `volts hub/V5`. The first line that `nihilo step` writes names all of them (docs/STEP.md).

## What the compiler adds

Every addition is reported. Yours counts instead: a capacitor between the same two nets with at least half the value, placed `near` the
pin.

- `I001`: decoupling capacitors that datasheets ask for, for twice their voltage
- `I002`: I2C pull-ups for the capacitance of the bus, at 400 kHz or else 100 kHz
- `I003`: pull resistors for pins that must not float
- `I004`: level shifters
- `I005`: test points for supplies, programming and serial, where no lead of a connector is within reach
- `I006`: tracks and gaps of 0.15 mm, vias of 0.5 mm for pins 0.4 mm apart or closer, if `rules` say nothing

They have paths such as `env.c_vdd`, `bus.r_sda`, `mcu.c_pd7` for `place`, `value`, `vary` and `expect`.

## Packages

What `use` names is a package: a directory, and its path is its name. `nihilo explain` lists all that there are, `nihilo explain sht40`
shows pins, ports, arguments and stimuli of a part. One in the project hides one of the registry with the same name:

```
packages/my/level/package.nhl          its parts and modules
packages/my/level/test/                a device that tries it out, no part of the package
hw/main.nhl                            says: use my/level
```

docs/PACKAGES.md says what stands in `package.nhl`.
