# The source language

A project is a directory:

```
nihilo.toml        name, version, which files belong to it
hw/main.nhl        the hardware, as text
fw/*.c             the firmware
packages/          the project's own packages (optional), such as packages/my/level/package.nhl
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

Firmware whose sources are lost, or that somebody else has built, is one file
`["fw/old.bin"]` with the bytes of the flash. It is flashed and simulated as it is, and
does not follow when the hardware changes.

**Several controllers.** With more than one microcontroller on the board each has firmware
of its own, below its path instead of below `[device]`:

```toml
[firmware.hub]
sources = ["fw/hub.c", "fw/protocol.c"]

[firmware.radio]                  # of a controller in a module: [firmware."wireless.mcu"]
sources = ["fw/radio.c", "fw/protocol.c"]
defines = { CHANNEL = "7" }       # these beside those of [device], which all are given
```

Each is compiled, linked and flashed by itself, and hears in its `board.h` of all parts, but
only of its own functions. Two controllers may have a function of the same label: `led` of the
one is `hub.led` wherever a scenario or a command names it, that of the other `radio.led`.
In the simulator each runs its own program, all by the same clock.

**A machine** has `[machine]` in place of `[device]`, with a name, a version and its source. Its devices lie in directories
below it. Where one is that lies elsewhere, because it is a product of its own, stands in a table; the source and all
that is written for the machine call it by the name on the left:

```toml
[machine]
name = "arm"

[machine.devices]
joint = "../joint"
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
`0.12USD`, `0x44`, `16KiB`, `90deg`, `115200baud`, `250C/W`, `20N`, `12Nm`. A bare number is a
plain count, except that resistances may drop the unit: `Res(10k)`. A range is
`3.2V..3.4V`, `..300ns` or `1mA..`. A list is `[330, 470, 1k]`.

**Names** start with a letter or `_` and may contain letters, digits, `_` and `-`. Pins and
pads are called what their datasheet calls them, also `1B` or `3V3`: behind a dot and in the
definition of a part that is a name and no number. One with other signs stands in quotes, as in
`pin 5 "D+" passive` and `u."D+" -- DP`.

## A device

```
use passive
use mcu/ch32v003, sensor/sht40, display/oled-096
use led/indicator, led/ws2812b
use diode/m7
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
    net LEVEL                        // a plain signal
    net VRGB 4.4V                    // behind a diode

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
    V3V3 -- rbleed: Res(3.3k) -- GND                  // why: "Scenarios", what a terminal does

    oled: Oled096
    oled.VCC -- V3V3
    oled.GND -- GND
    mcu.i2c(bus) -- oled.i2c                        // the same function once more

    rgb: Ws2812b
    usb.vbus -- drgb: M7 -- VRGB                    // USB may bring 5.5 V, the lamp bears 5.3 V
    rgb.VDD -- VRGB
    rgb.VSS -- GND
    mcu.pwm(colors) -- rgb.DIN
    V3V3 -- c1: Cap(100nF) -- GND
}
```

`use` names the packages whose types a file may write. Every file, every package
included, has its own list. A `part` or `module` that only this device needs may stand in
`hw/main.nhl` as well, beside `device` and written as in a package.

`net NAME 3.3V` declares a supply. Wiring two different supplies together is an
error, always. Every device needs exactly one `ground` net. `net VIN 8V..25V` is a supply that may have any voltage between the two, such as
that of a battery or of a brick that somebody else buys: each rule of `check` takes the end that is worse for it. A `port` of a module
says in the same way what may be put on it.

`net VIN 8V..25V` is a supply that is not one voltage: a battery, a socket for several adapters. `check` looks at the device twice, with
every such net at its lower end and with every one at its upper, and says at which end something is wrong. Capacitors that are added
are chosen for the upper end, and so are the distances of the copper. What it really has in a scenario comes from the
source in the harness, as always, and `board.h` has no number for it. At the port of a module a range says what the module can do
with: `port vin 8V..30V` takes a net of 24 V, and one of 12 V..36 V is an error. Nets inside of the module that are declared so
have, behind a fuse, a coil, a diode or a switch, what stands at the port.

A net may say what its copper has to stand, and two of them that they belong together:

```
net MOTOR 24V amps 10A               // carries 10 A for good
net PHASE_A amps 20A volts 30V       // a signal that reaches 30 V
pair USB_DP USB_DM 90ohm             // laid side by side, 90 ohm between them
pair TX_P TX_N 85ohm within 0.127mm // one at most this much longer than the other
sense amp.INP at shunt.A             // measures at this end of the shunt
```

`amps` comes before `volts`. What follows for width, vias and distance is told in
`report.md`, and docs/FAB.md has the formulas. The rule check holds the distances and says
whether a pair is one. USB of 12 Mbit/s over less than 100 mm works without: there a wrong pair is a warning, at
480 Mbit/s and for whatever is faster an error. Whether the copper is wide enough for its current is judged by the
physics from the current of the scenarios. `nihilo fab` gives a net that carries much in a scenario
its room without `amps`, and says so (F031); where the source states more, that counts.

`sense PIN at PIN` is for whatever measures millivolts: a milliohm of copper counts like a
milliohm of the shunt. Both pins are connected as usual, with `--`; `sense` says that the copper of
the first goes to the pad of the second and touches nothing else of the net on the way, not even the
ground area. A layout in which it does is refused (F024).

**What can end a wire:** a net; `part.PIN`; `part.port` or `part.port.role`; a
part with an obvious way through it (resistor, capacitor, diode, LED, switch), in
the direction the package defines (anode to cathode); a part with a single pin, as in
`V3V3 -- tp: TestPoint`; a module's port as `module.port`; or a microcontroller function.

**Microcontroller functions.** `mcu.i2c(bus)` asks for *some* I2C peripheral and calls
it `bus`. The compiler picks pins and peripherals so that everything fits, writes the
choice to `nihilo.lock`, keeps it stable from then on, and tells the firmware through
`board.h` (`BOARD_BUS`); `nihilo explain board.h` prints it. Kinds: `out` and `in` (role
`pin`), `pwm` (role `out`), `adc` (role `in`), `i2c` (`sda`, `scl`), `uart` (`tx`,
`rx`). Wires are named from the microcontroller's side on both ends: `tx` is the one it
sends on, so whole interfaces connect without crossing. Where both ends are microcontrollers,
`hub.uart(link) -- radio.uart(host)`, each sends on its own `tx`, which leads to the `rx` of
the other. The same label always means the
same function. `role: PIN` fixes a pin: `mcu.in(key, pin: PC5)`. A pin wired by name
(`mcu.PD4 -- ..`) is taken and will not be assigned. Several `pwm` outputs get timers of
their own as long as there are any; those that share one share its frequency.

**Values inside a module.** `value usb.cout 22uF` gives a part inside a module another
value than the module does. What else the module asks of that part stays, its voltage for
instance. The same works for a part that the compiler adds: `value bus.r_sda 2.2k`. A part of
your own has its value where it is declared.

### Board

```
board {
    size 50mm x 38mm
    corner 2mm
    screws "M2.5" inset 3.5mm            // one hole in every corner; or "M2", "M3"
    hole "M2.5" at 25mm 3.5mm            // a single one
    layers 2;  thickness 1.6mm           // 0.4, 0.6, 0.8, 1, 1.2, 1.6 or 2mm; 4 and 6 layers: 1.6mm
    heatsink bottom 30mm x 30mm at 25mm 20mm 4C/W through 0.5C/W   // see below
    copper 35um                          // 35 (1 oz), 70, 87.5, 122.5 or 157.5um
    color green;  finish hasl            // or leaded-hasl, enig
    test-points auto                     // or none: no test points, and no spots of bare copper for the jig
    rules { track 0.2mm; power-track 0.4mm; clearance 0.2mm; via 0.6mm drill 0.3mm; edge 0.5mm }

    place usb.j edge bottom at 14mm      // or left, right, top; `at` runs along the edge
    place link edge right                // stands along it, anywhere
    place oled at 25mm 23.6mm rot 180deg // exact
    place c1 near mcu.VDD within 2mm     // 3 mm where nothing is said
    place env away usb.ldo 12mm          // at least
    place rled bottom                    // on the solder side
    text "TX" near link.P2              // on the side of the part; a pin with a hole: component side
    text "Sentinel" at 8mm 9mm rot 90deg // its centre, on the component side
}
```

`place right at 0mm -34mm rot 90deg from left` counts from the middle of another part and turns with
it: two sockets that take one module. The other part needs an `at` of its own.

Round boards and pieces that are cut out:

```
board {
    circle 80mm                          // instead of `size` and `corner`
    screws "M3" circle 70mm count 4 from 45deg    // on a circle around the middle
    cutout circle 20mm                   // in the middle, or `at 20mm 30mm`
    cutout 12mm x 3mm at 40mm 60mm corner 1.5mm rot 30deg     // a slot; corners of 0.5 mm if nothing is said
}
```

Any other outline is a polygon, corner by corner, once around the board; `corner` rounds one off:

```
board {
    outline {                            // instead of `size` and `corner`
        at 0mm 0mm corner 4mm
        at 64mm 0mm
        at 64mm 26mm corner 6mm
        at 36mm 26mm corner 3mm          // points inwards: 0.5 mm at least, for the cutter
        at 28mm 56mm
        at 0mm 56mm
    }
}
```

The smallest coordinates are 0. `edge left` and its like mean the sides of the rectangle around it.

Copper stays as far from a cut-out as from the edge, and no part reaches over it. A circle has its
lower left corner where the square around it has one, and `edge bottom` is the lower side of that
square. Where that side is round, a part stands as far inwards as its corners need, and a socket
ends at the chord that is as long as the socket is wide; `at` moves both along the round edge.
A sensor with a `shaft` port, the only one of the device, stands exactly in the middle of a circle:
there the shaft ends whose magnet it reads. `place enc bottom` turns it to the other side, any other
`place` of this part puts it elsewhere, and so does an opening in the middle.

**`heatsink`** is anything that takes heat out of a side of the board: fins, the housing, the
structure of a machine. It states the area that touches the board and its middle, its resistance
to the air around the device (also where the board sits in an `enclosure`), and behind `through`
that of the pad between the two: thickness / (conductivity x area). `with 8W` adds what others heat
it with, such as a motor in the same housing. Nothing may stand in this area on that side (P010).
It counts for the heat only: order it and fix it yourself, with a pad that insulates.

Coordinates are millimetres from the lower left corner, y up. Each `place` gives one hint,
and several for one part add up. Everything not placed is placed by the compiler, a display
upright if it can be (F022). The same words work in a block behind a part:
`c1: Cap(100nF) { near mcu.VDD within 2mm }`. So does `owned`: `servo: Mg90s { owned }` says that whoever
builds the device has it already. It stays in the circuit, the drawings and the enclosure, and is in no price, nor in
`limits { cost .. }`; the order sheet lists it apart. The assembler does not get it, so you solder it yourself. What the part
needs beside it, an `accessory`, is still bought. Where `board` says nothing it is 50 x 40 mm with
corners of 2 mm, has two layers of 35 um, is 1.6 mm thick and green, `hasl`.

`layers 4` puts ground on the second layer and areas for the supplies on the third, `layers 6` has
two of ground and one for supplies, see "Layers" in docs/FAB.md. `copper` is then that of the two
layers outside, 35 or 70 um; those inside have 15.2. Six layers need `finish enig`. How far the
layers are apart is the build of the factory: without a word its usual one, else
`stackup "JLC04161H-3313"`, for example, which brings the ground closer to the tracks and leaves
the cheaper assembly service. docs/FAB.md has the list, C060 says what does not go together.

A part whose footprint has an `edge`, such as a socket, reaches through the edge it is
placed at. Any other stands just inside, its longer side along the edge. `near` a pin is
measured between the centres of the pads, `near` a part and `away` between the areas the
parts need. `place ntc feels q` is no wish for a place: it says that this thermometer is there for the heat of `q`, not for
that of the room, so nobody warns that it gets warm (P007).

`color` is the solder mask: `green red yellow blue purple black white`. Green, with
`finish hasl`, is the cheapest and allows the finest webs between pads. Further `rules`,
with their defaults: `hole-to-hole 0.5mm`, `hole-clearance 0.2mm`, `mask-margin 0mm`,
`part-gap 0.5mm` between the pads and bodies of two parts, `silk-width 0.15mm`, `silk-text 1mm`, the height of all letters. A `text` may have the
letters, digits and signs of ASCII, and `µ Ω ° ±`.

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

Metrics: `cost`, `bom-lines`, `supply-current`, `current PART`, `peak-current
PART`, `rise-time NET`, `ripple NET`. `maximize` asks for as much as possible of one.

`cost 8USD from 100` holds at 100 pieces, whatever `quantity` is: so the first five can be ordered of what is meant to
be cheap in a series. Without `from` it holds at `quantity`.

`lasts 10h in too-hot` asks `sim` whether a full battery, such as `world/battery-pack` in the harness, lasts that long at
what the scenario `too-hot` draws on average. It may stand several times, for several scenarios. Without it `sim` still
says how long the battery lasts.

Without `limits` a device is made 5 times and used at 0 to 40 C, and nothing else is
limited. The values of `enclosure` above are the defaults; without the block there is none.

`ears 4.5mm [left right top bottom]` puts ears on the floor with holes of that size, to screw the case onto
something: on the left and the right unless sides are named, two on each side or, where that is short, one.

What reaches over the edge of the board farther than the wall is refused, unless it is a socket or a button: `gap 6mm` makes room
inside, `stands-out mcu` allows it for an antenna that shall look into the air. `limits size` counts it.

`text "MAX 5V" at 20mm 15mm [rot 90deg] [size 6mm] [on base]` cuts words into the outside of the lid, or of the base, 0.4 mm deep and
readable from there; the point is their middle in the axes of the board, the size, 5 mm unless you say so, that of a capital letter.
`magnet 10mm x 2mm at 14mm 11mm [46mm 11mm ..] [on lid]` makes seats for round magnets in the base or the lid. They go in from inside, before the
board, and stay behind 0.8 mm of plastic.
`door 50mm x 24mm at 30mm 20mm [on lid]` leaves that hole in the base, or the lid, and makes a plate that closes it level with the
outside: what lies behind it, such as cells, can be changed without opening the case. Two screws of the kind that closes the case hold it, beyond the
two ends of its longer side; they need some 9 mm between the outside and the board, and the message says which `below` gives them that.

An enclosure needs at least two screws in the board. `gap` is the air between the board's
edge and the wall, `below` the room under the board, `above` the air over the tallest
part.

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

What a device has around it in the air touches no wire. A `Wlan` is an access point with an address for
everybody who knows the password, a `WlanServer` a computer in its network, and an `MqttBroker` one that passes
messages on; they are there because they stand in the `harness`:

```
harness {
    air: Wlan
    server: WlanServer          // `expect server "hello"`, `send server "1"`
    broker: MqttBroker          // instead of it: `expect broker "room/climate 21.5"`, `send broker "topic text\n"`
}
```

A `UsbHost` offers 1.5 A. `UsbHost(500mA)` is the port of a computer, `UsbHost(3A)` a stronger
charger: each says so with its resistor on CC and switches off when a device takes more. `nihilo
explain world` lists what else there is.

## Parts that carry load

Brackets, links and housings stand beside `device`, each a `solid` made of features that have
names. `nihilo solids` writes them to `build/solids` as STEP and STL, `check` tells their size and
mass, and `fab` puts them into the package.

```
solid Shoulder {
    material "6061"                  // PLA, PETG, ABS, ASA, PA12, 6061, 7075, 5052, 304 or DC01
    made milled                      // or sheet, or printed, which it is without a word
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

**Place.** All numbers are in the axes of the solid; what is printed lies with z up. `at X Y Z`
is where the middle of the underside comes, several places give several copies. `along x` lays
a form down so that its length runs along x, `along back x` the other way, and
`turn z 30deg` turns it in place. An outline is drawn as somebody sees it who looks at
the top of the form: along x to the right is y and up is z, along y to the left is x and up is z.

**Forms.** `box`, `cylinder` and `plate` add material, `turned` adds an outline of radius and height
turned round z, and `cut box`, `cut cylinder`, `cut plate`, `cut turned` take it away. An
outline is a list of `point X Y [round R]`, or a list of `circle D [at X Y]` around which the
shortest line is drawn: two make a link or a slot, four a plate with round corners.

**Holes** start in a flat side of a form that was added: `top` and `bottom`, of a box also
`left` and `right` (low and high x), `front` and `back` (low and high y). `at` has the two
numbers that the side leaves open, so `x y` in the top and `y z` in the left; without it the hole is in
the middle of the side. `through` goes as far as the form does, `depth 10mm` on into whatever lies
behind; a `through` that ends before something else is told (`M014`). `head 10mm depth 4mm` sinks the head of a screw, `cone 6mm` one with a cone of 90 degrees.
`ring 6 across 48mm [start 30deg]` and `grid 2 x 3 by 31mm x 20mm` make a pattern around each place.

**Edges** are named by the two sides that meet there: `round bend 3mm wall.right foot.top`, `bevel rim
1mm bore.side boss.top`. `side` means all the sides around, so `foot.side foot.side` are the upright
edges of the foot. Features are made in the order in which they stand; round first and drill
afterwards.

**Thin on purpose.** `thin window 0.6mm` after a cut called `window` says that a wall beside it may be as thin as that, such as one
that a lamp shines through. `M006` then speaks only of what is thinner, or thinner than a mill can leave standing.

**Sheet metal** is a flat `box` with flanges, which a maker cuts out with a laser and bends:

```
solid Clip {
    material "5052"; made sheet
    box base from 0mm 0mm 0mm to 60mm 40mm 2mm
    flange wall 30mm on base.right up
    flange tab 20mm on base.back down radius 3mm turn 45deg wide 20mm at 15mm
    hole screws 4mm in wall.top through at 10mm 18mm, 30mm 18mm
}
```

A flange begins to bend at the side it is `on`, `up` towards the top of the sheet or `down` towards the bottom, by 90
degrees or what `turn` says. Its length counts from where the outer faces of both would meet, `radius` is that inside of the
bend, as large as the sheet is thick unless you say so. It is as wide as the side, or `wide 20mm` in the
middle of it, or with `at` in the place along x, y or z; slots beside a narrower one keep the sheet from tearing. Its sides
are those it had while it lay flat: `wall.back` is the free end, and `wall.top` goes on from
`base.top`. So another flange can begin there. `solids` tells how large a sheet it takes.

**Loads.** `load NAME` puts a force in `N` or a torque in `Nm` on one side or more, `along [back] x`, y
or z of the solid; a torque turns about an axis through the middle of these sides. Loads with the same name act
together, others one at a time. `hold` names the sides that do not move. The computed stress is held against the strength of
the material, and for prints also against that between the layers, which lie flat in x and y:
`solids` and `check` say how many times the load the solid holds, and warn below twice (`M007`). Look at the line below it, too: where the
solid gives way most, how far and in which direction, for a load that points the wrong way passes as easily. That takes
some seconds for each load, once. A side is called as at an edge; `foot` alone means all its sides.

`hold screws with "M4" "8.8" into "6061" 8mm` says that screws of this size and class sit in the holes `screws`, 8 mm deep in a
thread in that material; without `into` they have nuts. Then you also hear how many times the load they hold (`M008`). The
classes are 8.8, 10.9, 12.9 and A2-70, the sizes "M2" to "M12".

**From a package.** A package may hold solids and gears of its own, and `use` adds them to those of the
device: `use gear/cycloid-mj5208` brings a whole drive with its housing.

**What is bought** and sits in a solid, such as a motor or a bearing, brings its holes along if its package
has a `mount`: `motor: Motor { in wall.left at 20mm 36mm turn 45deg }`. Its features are called
`motor.screws` and the like.

### Putting it together

A solid with `bought "bearing 61811-2Z" 81g` is not made: it stands for something that comes finished, as far as other
parts meet it, and weighs what you say. `assembly` puts solids together, in the order in which somebody does it:

```
solid Box {
    material "6061"; made milled
    box body 60mm x 60mm x 30mm
    hole room 40mm in body.top depth 20mm
    hole screws 3.3mm in body.top depth 12mm grid 2 x 2 by 48mm x 48mm // as wide as the drill for the thread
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

**`put`** takes a solid or an assembly that stands before this one. `as` gives it a name of its own, `at`, `along` and `turn` place it as they do a
form in a solid, `ring 8 across 99mm start 11deg` puts eight on a circle, and `on left.Box` measures from the axes of something that is
there. It moves in along a straight line from above, or `from x`, `from back z` and the like, in the axes of the assembly.
`glued` and `pressed` say how it stays without screws, `pressed 0.02mm` also by how much it is too large for its seat.

**`screws`** puts one into every place of a hole, head where the hole begins, or with `back` at its other end:
`screws lid "M4" 12mm "10.9" in Lid.screws`. The class is 8.8 unless you say so. In a hole with a `cone` they are countersunk (ISO 10642), otherwise
they have a socket head (ISO 4762) or behind the length `button` a low round one (ISO 7380-1). `tapping` makes them screws of that size for
plastic. A countersunk screw is as long as it is with its head. Draw the hole for a thread as wide as its core; a nut or an insert is
a solid that was bought.

`check` and `solids` go through the steps. Whatever would be in something else or finds its way barred is `M009`; screws
that are too long or too short, that hit nothing with a thread, or that no key can reach are `M010`; what nothing holds is `M011`. You
get the steps in words, with what each part comes to rest on and how deep every screw goes, the mass and inertia of all, and the lists of what to make and what
to buy: `solids` and `fab` write them as a text with the name of the assembly.

The device itself is there to be put, too, by its name: `put Lamp` is all of it, closed, and `put Lamp.board`, `Lamp.base`, `Lamp.lid` and
`Lamp.buttons` are its pieces, called `board`, `base`, `lid` and `buttons` unless you say `as`. Each stands in the axes of the board: x and y begin at
its lower left corner, z at its upper face, so that pieces put without `at` stand as they do in the device.

```
assembly Desk {
    put Foot at 20mm 15mm -11.6mm
    put Lamp glued
}
```

Where the parts and the walls are is known once the board is laid out, so `solids` and `fab` go through such an assembly, and `check` only says
that it waits. `solids` also says from where to where each piece reaches. Its parts are boxes there, its screws and cables are not looked
at, and it has no mass. `view.html` shows the solids around the device.

### Gears

`gear` holds the numbers of a cycloidal gear once, and solids take from it what has to fit:

```
gear Reducer {
    lobes 15                          // so many turns of the crank make one of the output
    rollers 8mm x 28mm across 80mm    // steel pins, one more than lobes, on a circle
    offset 1.5mm                      // from the axis to the middle of a disc
    discs 2 x 10mm gap 1mm            // gap below, between and above them
    bearing 25mm x 37mm x 7mm rated 4300N // in each disc, on the crank: 61805 with its load rating
    outputs 8 x 6mm x 30mm across 54mm // steel pins that take the slow turning out
    screws 4 x 3.4mm across 16mm      // hold the crank together
    play 0.05mm                       // by which a disc is smaller all around
    torque 10Nm                       // that the output has to hold
    friction 0.1 drag 0.02Nm          // of the discs on rollers and output pins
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

`disc` is a whole disc, and all of them are equal. `ring` cuts the room for the discs and the seats of
the rollers into a housing, `crank` stands on what the motor turns, `cap` is the second eccentric,
without which no bearing would pass, and `output` cuts the seats of the pins. The floor of the
ring is where the crank begins, and the output lies on the rim. `at` and `turn` move a part in its side as
they do a bought one. Numbers with which the gear cannot turn are refused as
M004. `check` tells the backlash, and with `torque` how far the output gives way and
how many times that torque the discs hold; below twice it warns. `play` decides both: a smaller one brings more
rollers to bear, and how small a printer can keep it only a test print tells. With `friction` it says how much of the
work at the crank comes out at this torque, a half, a quarter and an eighth of it; `drag` behind it is what turns the crank without a load, for seals and
grease, and with the bearing's basic dynamic load rating, `rated 4300N`, how many turns of the output nine of ten
bearings outlive at that torque.

## Scenarios

A scenario is a story and what must hold. It stands on its own in the source, beside the `device` or the `machine` and not in
its braces. `sim` runs them all (`sim NAME --live` plays one by the clock on the wall, with
its serial cables as ports of this computer), `evolve` uses them
to judge variants, `redteam` to judge damage.

```
scenario too-hot for 4s {
    ambient 25C                                        // default
    at 1s set env.temperature 45C over 500ms           // a knob of a part
    at 2s press sw for 80ms                            // same as pulsing its `pressed`
    at 2s pulse host.volts 0V for 5ms                  // and back
    at 3s send term "status\n"
    at 3s ambient 60C over 1s
    at 3.5s hang mcu                                   // its program stands from now on

    expect volts V3V3 3.2V..3.4V from 20ms             // `from` and `to` are optional
    expect current mcu ..10mA from 1s to 2s
    expect temperature any ..85C from 1s               // of one part, or of all whose temperature is known
    expect frequency buzz 2.6kHz..2.8kHz from 1.8s to 2s
    expect pulses led 3..5                             // or exactly: `pulses led 4`
    expect lit oled 200.. by 3s                        // at some moment until then
    expect lit oled 0 to 90ms                          // all the time until then
    expect color rgb "#ff8000" by 1s
    expect term "ALARM" by 2s
    expect term never "ALARM" to 1s                    // and not before
    expect term "T=" from 1s to 2s                     // once in between, whatever came earlier
    expect term never "ERR"
    expect fault term "typed faster" by 2s             // the model of the part says so, which fails a scenario otherwise
    expect oled "500 g" by 1s                          // it stands on the display
}
```

`at 0s fill mem "test/calibration.bin"` puts a file of the project into a memory on the board, from address 0 on, as if it had been
written before it was soldered; in a machine `fill hub/mem ..` takes a file of the machine. The parts of `memory/i2c-memory` and
`memory/spi-flash` can be filled, and any part of the board whose model has a `.console`. More than the memory holds is a fault.

| expected | what is measured |
|---|---|
| `volts NET 3V..4V` | the voltage against ground does not leave the range for a picosecond of the window, a supply not for 10 ps: what is shorter there, the tracks would swallow, and they are not in the circuit. A microvolt beside a limit is less than the simulation knows of any net, and still inside; beside one below 1 mV it is a thousandth of the limit |
| `current PART ..10mA` | average over the window of what the part draws from its supply. Of a part with two ends it is all that flows through it, whichever of its elements it takes, both ways counted as positive; of one with more ends and no supply pin, what flows through the first element of its model: a capacitor that is charged and discharged does not average to nothing |
| `temperature PART ..80C` | what the model of the part tells during the window. Where it tells nothing: the warmest air of the scenario and what the mean heat of the window makes of it by `theta-ja` if it goes on for good. `temperature any` is this for each part of which one of the two is known, as in `safety` |
| `frequency NET 1kHz..2kHz` | half the number of edges in the window, divided by its length |
| `pulses NET 3..5` | rising edges in the window. An input on the net tells high from low. While its part has no supply there are none, so `pulses NET 0` holds as well when the receiver is dead: expect its supply too, `volts V3V3 3.2V..3.4V` |
| `lit PART 200..` | pixels that are not black, looked at every 10 ms. A light such as `led/ws2812b` has one |
| `color PART "#200000".."#ff1010"` | the colour of every pixel, likewise; red, green and blue are each between the two |
| `PART "text"` | what the model of a terminal shows with `nh_console`. The end of the text comes in the window; it may begin in an earlier line, as in `"ready\r\nT=2"` |
| `DISPLAY "text"` | it stands on the display, looked at every 10 ms and at both ends of the window. The model names the letters of its driver, and they are found among the pixels in any size, place and two colours, also on a display that is turned. The text stands in one line and one size; the degree sign of `OLED_DEGREE` is a `°` here. `nihilo sim` lists what was read |
| `PART never "text"` | it does not come in the window; of a display: at no look it stands there |
| `fault PART "text"` | the model of the part reports a fault with this text in it for the first time in the window, or any fault without a text. Such a fault fails the scenario no more from the beginning of the window on; it stands in the report as a remark |

The window is `from 1s to 2s`; without `from` it begins with the scenario and without `to` it
ends with it. `by 2s` is for what has to happen once until then. `lit` and `color` without
any time mean the end of the scenario.

Nets are named by net name, function label (`led`, `bus.sda`) or pin
(`mcu.PD4`). What a scenario does without `at` happens at its beginning, and
`at 1s { press sw; send term "x" }` does several things at once. A `press` lasts 100 ms where
nothing is said.

`hang mcu` is what a crashed program is: it does nothing more and no interrupt gets through, while the timers with their
pulses, the converters and the watchdogs of the chip go on. So a device can be asked whether it is safe when its program is
dead. Any reset ends it: that of a watchdog, that of a pin, and the return of a supply that was gone.

A terminal feeds the device through its serial input even while the supply is unplugged, in
the simulation as on the bench: the supply then stops at about 2 V instead of falling to
nothing. A USB-C source that sees more than 0.8 V does not switch on, and the device stays
dead. With 4.7 k in the line to the input and 3.3 k from the 3.3 V supply to ground, as in the
`sentinel`, it starts. For a real start from nothing pull both cables,
`at 1s set host.connected 0` and `at 1s set term.connected 0`.

What several scenarios begin with is written once, beside them, and stands in each one that names it, as if it were written there.
So its times count from the beginning of the scenario too:

```
before calibrated {
    at 100ms press zero
    at 3s set cell.load 500g
    expect scale "calibrated" by 6s
}
scenario weighs for 8s {
    before calibrated
    at 6s set cell.load 200g
}
```

For several devices at once, up to 64:

```
scenario relay for 3s {
    nodes 3 chain term          // what node k sends from `term`, node k+1 receives there
    at 1s node 0 press sw
    expect node 2 term "T=" by 2s
}
```

The word `judge` in a scenario makes it the one by which `redteam` tells whether an attack did harm (`nihilo explain R008`
says which one it is without that). Take one in which the device does what can become dangerous, and keep it short: every
attack plays it from its beginning, and simulates between 1.3 and 2.5 times its seconds. Hundreds of attacks on a story of 1 s
are through in a minute or a few; a story of 84 s that others judge just as well makes them wait for nothing. While
`redteam` runs it tells what is left.

A stimulus called `temperature` follows the ambient until it is set.

## When a part breaks

`limits` is the budget of the design, `expect` what the sound device does in one scenario at its time.
`safety`, at most once in a device, is the little that has to hold even when any one part of it is broken:

```
safety {
    volts VSERVO -1V..16V                       // always: in every scenario, from beginning to end
    volts V5 4.5V.. within 50ms                 // but for 50 ms at a stretch: a lower limit needs that, for every net begins at 0 V
    current motor ..2A
    temperature any ..150C                      // every part whose temperature is known
    when set estop.closed 0 {                   // from this act on, until the scenario ends or undoes it
        volts VSERVO ..4V within 100ms
    }
    told by pc, red                             // of all that speaks, shines or sounds only these count
    accidents shorted, reversed                 // scenarios in which the world outside is at fault
    exclude rtop half, q.G open "why it cannot happen here"
    second-fault after start                    // it is an error, not a warning, if a fault stays hidden and the next one is dangerous
}
```

A line is `volts NET`, `current PART`, `frequency NET` or `temperature PART` with a range, and what is measured is
what `expect` measures. The act of a `when` is written as in a scenario, without `at`. For the temperature of a part its
package must have `rating { theta-ja .. }`, or its model tells it (`tells temperature`, under "Packages").

`nihilo faults` breaks every part once, in each way in which such a part breaks, at a few moments of every
scenario, and says which promises that breaks (H003) and of which faults nobody is told until a
second one is dangerous (H004). `nihilo faults q` plays those of one part, `nihilo faults "q always-on"` one;
`--list` only names them, `--rounds 1` stops after the first moment. `exclude` takes the same words, or
the path of a part for all of its faults; what is excluded is played last, and the report says what
would have come of it. `build/faults/faults.md` has every fault in a table.

What breaks while the promise of a `when` holds has as long as after the act: the time after `within`. A line without `within` must hold in
every instant, one with it may be broken for that long at a stretch. A current is the mean of 10 ms. Firmware that has
gone mad is not among the faults: `nihilo redteam mad` holds these promises against it (R021).

## Machines

A machine is devices on bodies that joints hold together, with cables between them. Its project
has `[machine]` in `nihilo.toml` where a device has `[device]`, and each of its devices is a project
of its own in a directory below: checked, simulated and ordered alone with `nihilo -C hub ..`.

```
nihilo.toml        [machine], name and version
hw/main.nhl        the machine
hub/               a device: nihilo.toml, hw/main.nhl, fw/
boards/joint/      another one
```

`nihilo init --from lever` writes a small one with all its files.

```
use hub boards/joint              // devices, by their directory

machine Arm {
    brief "One joint of an arm"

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
        over shoulder                     // all joints that it bends or twists over: `over pan tilt`
        wire VIN to VIN section 1.5mm2
        wire GND to GND section 1.5mm2
        wire CANH to CANH
        wire CANL to CANL
    }

    stop estop { press hub/estop; cuts hub/VSERVO 0V..1V; within 50ms }

    limits { cable-drop 3%; ambient 10C..40C; mass 2kg; quantity 1 }
}
```

**Units.** `drive1: Joint24(NODE: 1)` is one use of the device whose source begins with
`device Joint24`; use it as often as needed. Each unit is a circuit of its own. What stands in
parentheses are macros for its firmware beside the `defines` of its project: numbers, words and
texts, in the units that the firmware takes them for. `on` says on which link it sits and where the
middle of the underside of its board is, `mass` what it weighs there. `without bench` leaves out a part of the `harness` that stood for the
world while the device was tested alone, and that the machine now has for real. `set end.position 1` says
how whoever builds the machine sets a switch of this one: every scenario begins like that, and the termination
of a bus counts only if its switch is on.

What is no board, such as a motor or a bought servo, belongs to the device that it is wired to: as a part beside the others if
its package says `off-board`, else in the `harness`. Its weight is part of the `mass` of a link or of a unit. It turns
a joint if its package has a `port` with a `shaft`.

Everything in a unit has the name of the unit in front, in the source and in every report:
`drive1/q3`, `hub/V3V3`.

**Links** do not bend. `box` and `cylinder` stand on their place: in the middle of x and y, and from
there up along z. With a `material` they are full: `aluminium`, `steel`, `PLA`, `PETG`, `ABS`, `ASA`. A
`mass` counts instead of that of the material and is spread evenly. What somebody has measured or
taken from a drawing is said without shapes, `mass 640g; centre 0mm 0mm 90mm; inertia 1.2e-3kgm2
1.2e-3kgm2 2e-4kgm2`: about the centre, xx yy zz and, if they are not 0, xy xz yz.

**What links are made of.** `solid`, `gear` and `assembly` may stand beside the `machine`, and `use link/arm-mj5208` brings those of a
package. `body Base` in a link says that this solid or assembly is the link, in its axes; `body Arm` in the machine names the assembly of
the whole, in the order in which somebody builds it, with all joints at 0:

```
use link/arm-mj5208

machine Arm {
    body Arm
    link base { body Base; mass 1760g; centre 0mm -0.1mm 76.6mm; inertia 3.18e-3kgm2 3.19e-3kgm2 2.59e-3kgm2 }
}
```

`nihilo solids` then writes, beside a STEP and an STL file for each solid, `machine.step` with all of them where the joints put them, and
`machine.md`: what to make, what to buy, the boards, the cables with their lengths, and the steps. It tells the mass, centre and inertia
of every assembly as a link wants them, and `check` compares (J018, J019). `fab` puts these files into `mechanics/`.

**Joints** make a tree of the links. The one that no joint goes `to` stands still, with
its z pointing up. `at` and `turn` say
where the child lies in the parent while the joint is at 0. A joint is `hinge`, `slide` or `fixed`; an
axis is `x`, `y`, `z` or three numbers, in the frame of the child. Every joint that moves has a
`range`, or is a hinge that is `endless`. A slide has `force 200N` in place of `torque`, friction in N,
damping in Ns/m, stiffness in N/m, and `lead 8mm` in place of `ratio`: how far one turn of the shaft
moves it. `ratio 15` are 15 turns of the shaft for one of the joint; `ratio -15` the same where the joint
turns the other way round, as behind a cycloidal gear whose ring stands still. How heavy the rotor is to turn says the
package of the motor. A joint with a `drive` says what it does when that gets no orders, has no supply or
finds a fault: `safe coast` turns freely, `safe damp` is slowed by the shorted motor, `safe hold` keeps
its place and needs supply, `safe brake` has a brake.

`check` holds the `torque` or `force` of each drive against the weight that hangs on its joint, in the
pose in which that is hardest. `nihilo motion` tells these numbers and writes the machine to
`build/motion` as MJCF and URDF, for MuJoCo and other programs that train and plan. There each drive has a
motor that gives up to the `torque` of its joint, and the dry friction and damping that the package of the motor says.

`nihilo fab` plays the scenarios of the machine and makes the package of every device, unless the one it has still belongs to its source, and
puts all of them into `build/fab` with what makes a machine of them: the firmware of each unit with
its macros, `units.csv`, `cables.csv` with every wire to cut, `purchase.csv` with every part once for the
`quantity` of machines, and `order.md` with what to order and what all devices cost. `nihilo deploy` makes sure that nothing has changed since.

`turn z 90deg` may stand several times: one turn after the other, about axes of what the thing
stands on.

**Cables** join two connectors. Without any `wire` each contact goes to the one of the same name,
except those that the package calls `no-connect`, such as tabs that hold the housing. A contact is named
as in the package of the connector.

**Buses** may say what goes over them, and `nihilo check` works out how much of the time that takes:

```
bus joints on hub/CANH {
    rate 1MHz;  fast 5MHz                 // classic CAN without `fast`
    frames 12 of 16 bytes every 2ms       // six orders and six answers
    frames 6 of 8 bytes every 100ms
    load 70%                              // 80% if nothing is said
}
```

`on` takes a wire of the bus on any unit. A CAN frame counts with an identifier of 11 bits and as many stuffed
bits as it can get at worst; more than 8 bytes, or `fast`, make it one of CAN FD. On RS-485 and on a serial line
of one wire a byte is ten bits, and pauses between frames are not counted.

**Stops** are chains of hardware: what is pressed, which nets that takes the power from, whatever
the firmware does, and within what time. It may have several lines `cuts ..`, and all of them hold. `nihilo check` looks in the circuit for a way that
keeps such a net alive, with every pin of a controller at its worst. It finds none and says on which contacts, transistors and wires that
rests (J021, a search and no proof), it finds one (J020), or nobody can tell (J024). The range after `cuts` is that in which nothing moves any
more, not that of an empty net: 24 V for motors that do nothing below 5 V are `0V..5V`, and then a leak is no finding.
`..1V` without a lower end means as far below ground as above, -1 V to 1 V.

Scenarios of a machine know what those of a device do, with the unit in front, and what moves:

```
scenario reach for 3s {
    ambient 25C
    pose shoulder 45deg                   // where it stands at the beginning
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

`set`, `pulse`, `press`, `send`, `fill`, `hang`, `ambient` and `before` are those of a device. `block` holds a joint where it
is until `release`, or `for` some time, as firmly as a wall: how hard the drive runs into it is up to the `stiffness` behind `drive`, and
without one the force is that of steel on steel. `push` acts on a point of a link, in directions of the base;
without `at` on its centre. `cut trunk` cuts the whole cable. `expect angle` (of a slide
`position`), `speed` and `torque` (of a slide `force`) hold throughout, `from .. to ..` in a window,
or `by` at some moment until then. `expect temperature` is read, but nothing judges it in a machine yet. `rest` means that from then on no joint, or not the one named, is
faster than 1 mrad/s or 1 mm/s. What a joint says of its own `speed` and `torque` holds in every scenario without being asked for (J027). A joint that
may run against something should say the `stiffness` of its gear: how hard a blow is hangs on nothing else so much.

`nihilo check` looks at each device and then at the whole. `nihilo sim` plays the scenarios with the
firmware of all units, their cables and what the motors move; nets and terminals have the name of
their unit in front, as in `--wave tip/V5`. It writes what the joints did to
`build/sim/SCENARIO/motion.csv`, with angles in radians, and an expectation that nothing can judge
makes a scenario `NOT JUDGED`. `expect temperature` lays out the board of the part, and tells how hot
the part gets if the scenario goes on for good. `nihilo view` shows every scenario as a film in `build/view.html`,
with the links as the solids of their `body`; `nihilo sim --frames` writes the film of each to `build/sim/SCENARIO/film.html`.

`nihilo redteam` plays every scenario again and cuts each cable and each wire, opens each cable for 10 ms, holds each joint that
moves and presses each stop, always while a joint is at its fastest. No joint may be faster than its `speed` or get more than its
`torque` from its drive (R015), no part may be overloaded (R003), a stop has to stop (R016), and after a loose plug the
machine has to keep the promises of the scenario again (R017). So give every joint its limits.
Then it presses each stop while firmware gone mad moves all pins of all controllers, and says what the nets of `cuts` still get (J025).

## What the compiler adds

Every addition is reported with its reason, and nothing you wrote yourself is
duplicated. A decoupling capacitor of your own counts if it connects the same two nets,
has at least half the value and is placed `near` that pin.

| code | adds |
|---|---|
| `I001` | the decoupling capacitors datasheets ask for |
| `I002` | I2C pull-ups, sized for the capacitance of the bus at 400 kHz, or 100 kHz where that is all it allows |
| `I003` | pull resistors for pins that must not float |
| `I004` | a level shifter where a driver's voltage does not suit an input |
| `I005` | test points for supplies, programming and serial, unless the through-hole lead of a connector offers one; of leads less than 2.4 mm apart, such as those of a JST PH, the jig touches one |
| `I006` | tracks and gaps of 0.15 mm and vias of 0.5 mm where a chip has pins 0.4 mm apart or closer and `rules` say nothing of them: they cost no more |

Added parts have paths such as `env.c_vdd`, `bus.r_sda`, `mcu.c_pd7` and can be placed,
given another `value`, varied and measured like any other. Capacitors get at least twice the
voltage they will see unless you name one.

## Packages

A package is a directory with a `package.nhl`: any number of parts and modules,
plus the files they refer to. Its name is the path of that directory. A project keeps its
own packages below `packages/`:

```
packages/my/level/package.nhl          its parts, as in the example below
packages/my/level/level.c              the files it names, beside it
hw/main.nhl                            says: use my/level
```

A package of the project replaces one of the registry that has the same name. What stands in its
directory `test` is a device that tries the part out; it does not belong to the package.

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
    stimulus temperature 25C -40C..125C "air temperature at the sensor" ask "temperature of the air beside the jig" "治具旁的气温" within 2C
    stimulus humidity 45% 0%..100% bench 10%..95% "relative humidity" ask "relative humidity of the air beside the jig" "治具旁空气的相对湿度" within 8%
    behavior "sht40.c" { symbol sht40; supply VDD on 1V off 0.9V }   // `off` is not above `on`
    driver "sht40_drv.c" "sht40_drv.h"

    source { maker "Sensirion"; mpn "SHT40-AD1B-R2"; lcsc "C2909890"; cpl 0deg
             price 1.65USD; price 1.17USD from 100
             as-of "2026-12-23"; datasheet "https://.." }

    footprint "DFN-4" {
        dual 4 pitch 0.8mm span 1.6mm pad 0.6mm x 0.4mm
        pin1 -1mm 0.9mm
        keepout 1.5mm x 1.5mm              // no copper under the sensor, but on the other side
    }
    body 1.5mm x 1.5mm x 0.59mm color "#202020"
    opening vent 6mm x 6mm at 0mm 0mm 0.59mm
}
```

`lines` in `behavior` says that the model does nothing with a text before the end of the line, so that a scenario
which forgets it is told (S030).

**`class`** sets the letter of the designator and what the checks expect: `resistor`,
`capacitor`, `inductor`, `fuse`, `diode`, `led`, `transistor`, `regulator`, `mcu`,
`sensor`, `display`, `logic`, `connector`, `switch`, `sounder`, `test-point`, `motor`,
`servo`, `battery`, `gear`, `bearing`, `cable`, `relay`, `crystal`, `module` (a board of
somebody else's that is soldered to this one), `harness` or `other`. A `fuse` has a small `resistor` in its `model` and the current it carries
for good in `rating { amps 500mA }`.

**`pin <pads..> NAME <kind> <attributes..>`** Several pads may carry one pin. Kinds:
`power-in`, `power-out`, `ground`, `input`, `output`, `bidir`, `open-drain`,
`analog`, `passive`, `no-connect`. Attributes:

| attribute | meaning |
|---|---|
| `supply VDD` | the pin that powers this input/output cell |
| `operating 3V..3.6V` | recommended voltage at the pin; for `power-out` the output voltage, for `output` and `bidir` what it gives. `operating 3V..4.2V per cells` multiplies it by a parameter of the part |
| `absolute -0.3V..6V` | absolute maximum against ground |
| `over-supply 0.3V` | absolute maximum above the cell's own supply. Up to 1 V it also means that a diode leads from the pin to that supply; a pin that stands more above it, as that of a charge pump or a bootstrap, has none in the simulation |
| `vih 0.7`, `vih 1.4V`, `vih 0.22 0.956V` | guaranteed-high level: share of the supply, fixed, or both added; `vil` alike |
| `drive 40ohm`, `pull 45k` | output and internal pull resistance |
| `max 20mA`, `leakage 1uA`, `capacitance 5pF` | current it may deliver, what flows into it at most, what it adds to its net. The gate of a transistor leaks nothing in the simulation: there the worst case is that it keeps its charge |
| `draws 12mA` | of a `power-in` pin: the most that the part takes there while it works, without what its outputs deliver; `max` there is what the pin survives |
| `clamp-max 4mA` | what its clamp diodes bear for good; 5 mA where nothing is said |
| `resolution 7.8uV` | the smallest difference of voltage that the part tells here: the simulator solves the net that finely |
| `rests low`, `rests high` | of an `input` that switches a driver on, and that nothing in the part holds: the level at which it keeps still. C029 looks for a resistor that keeps it there until the firmware runs |
| `required` | must be wired even though nothing drives it |
| `optional` | may stay open: its maker says so. Then nobody complains of an open supply or input either. Not together with `required`, not at `ground` and `no-connect` |
| `thermistor ".."` | here a charger looks for the thermistor of its cell; the text says what it does without one: `thermistor "on ground it charges however cold the cell is"` |
| `inside` | of a connector: ends in its housing, behind a transformer or at a lamp, where no plug reaches it. `fab` sends no spark there and mixes up no wires |

A converter or an amplifier that tells less than 100 µV apart says so with **`resolution`** on each input
that its model reads finely, or `nihilo sim` rounds away what it measures: elsewhere a net counts as
settled when it moves by less than 10 µV. Whoever writes the package fills it in, with one step of
the converter at its largest gain or with its noise if that is more; the solver goes down to a tenth
of it, and no lower than 1 nV.

Whatever reads a level needs a `supply`, or `vih` and `vil` in volts. An `open-drain` pin that belongs to no
`port` only pulls down, and needs neither.

`cell io { supply VDD; vih 0.7; .. }` gives a set of attributes a name;
`pin 5 PA1 bidir cell io` uses it. **`through A B`** lets the part stand in a chain,
entered at A and left at B.

**`port NAME I2C { role PIN; .. }`** joins pins to an interface. The roles are named as the
controller sees them: `tx` of a port is wired to `tx` of the chip, whatever the pin of the
part is called. A port may leave out roles in parentheses:

| interface | roles | joins |
|---|---|---|
| `i2c` | `sda scl` | chip and parts |
| `uart` | `(tx rx cts rts)` | chip and part |
| `spi` | `sck (mosi miso cs)` | chip and parts; each part is selected by an `out` of its own |
| `half` | `data` | chip and servos: one wire on which both sides send |
| `can` | `tx rx` | chip and transceiver |
| `canbus` | `h l` | transceivers |
| `rs485` | `a b` | transceivers |
| `in` `out` | `pin` | |
| `pwm` | `out` | |
| `bridge` | `uh (ul vh vl wh wl)` | timer of a chip and gate driver |
| `phases` | `u v w` | power stage and motor |
| `encoder` | `a b (z)` | sensor of an angle and chip |
| `adc` | `in` | |
| `dac` | `out` | |
| `i2s` | `bck ws (play record)` | chip and sound; `play` leads to an amplifier, `record` comes from a microphone |
| `step` | `step (dir)` | chip and motor driver |
| `swio` | `swio` | programmer and chip |
| `swd` | `swdio swclk` | programmer and Arm chip |
| `usb` | `vbus gnd (cc1 cc2 dp dm)` | the cable |
| `usbfs` | `dp dm` | chip and socket |
| `shaft` | `shaft` | things that turn together |

Several parts share one `spi`, `i2s` or `half` as they share an `i2c`: `mcu.spi(bus) -- flash.spi`,
`mcu.spi(bus) -- imu.spi`, `mcu.out(imu_cs) -- imu.CS`. Where the function has a select line of its own, `BOARD_BUS_CS`,
the part that is wired first gets it, and that of each further one stays open for an `out`. An output that lets go while its
chip is not selected is `bidir`: two of kind `output` on one wire are an error. For I2C a port also states the
`address`, the highest clock `max` and any `pull-up` the part brings along. A port of one role is wired like a
pin: `port data PWM { out DIN }` takes `mcu.pwm(strip) -- lamp.data`, also through a resistor.
Wiring another function straight to it is an error. The pin of a `shaft` port on a part that is soldered, an encoder
below a magnet, has a number of its own and no pad.

**`off-board`** makes a part that is delivered with the device and wired to its board, but not
soldered to it: a motor, a servo, a battery, a cable, a bearing. It stands in the device, not in
`harness`, is simulated, judged by its limits, and listed in the order, and it has no footprint
and no place in the layout. Its `source` needs the `supplier` that sells it. Wire it to the nets
that lead to its connector. Any part may say what a piece weighs, `mass 17.5g`. `plug "PHR-2"` names the housing its leads
end in, by the maker's number, and at a connector the housing that goes into it: `check` compares them (C068).

```
part Motor {
    class motor
    off-board
    mass 17.5g
    source { maker "Works"; mpn "M-130"; supplier "Motor shop"; price 1.20USD; .. }
    ..
}
```

**`fails r open 59%, half 18% "document"`** says how an element of `model` breaks, with its share among the failures
of such parts if a document gives one. It replaces what is assumed of elements of its kind, so a way that it does not
name does not exist. `fails stuck at 1 "its contacts weld"` is for a part of the harness: the stimulus `stuck` stays at 1.
Without `fails` a harness part never breaks. The ways are those that `nihilo faults` prints.

**`tells temperature`** says that the model calls `nh_tell(p, NH_TEMPERATURE, celsius)` whenever it knows how warm the
part is, as `safety` and the reports need it.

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

`param NAME TYPE [at-least] [default] ["what it does, for nihilo explain"]`; types: `resistance capacitance inductance
voltage current power frequency time length temperature ratio baud number text`.
`Res(1k)` and `Res(value: 1k)` are the same. The catalog is a CSV file whose
columns are parameters, by their names, plus any of `mpn maker lcsc supplier usd basic footprint
lifecycle datasheet as_of cpl`, the last as `90deg`, `90deg seen` or `90deg alike`. Of the rows that match, those still recommended by the maker come
first, then those stocked on the assembly line (`basic` is 1), then the cheapest.
`at-least` parameters accept larger values. Further columns are for the definition, `model` and `behavior`;
one that nothing uses is a mistake. Lines
that begin with `#` are comments. Prices are `0.0012` or `100:0.0012 1000:0.0009`. To insist
on a product or a size, name the column: `Cap(1uF, footprint: "0805")` or
`Res(1k, mpn: "0603WAF1001T5E")`. The order number alone is enough, `Schottky(mpn: "SS34")`: the
row has the numbers. No row, no part: Nihilo does not invent components. The
first `param` is the value of the part: it stands in the parts list and on the drawing. A chip that `source`
gives one order number keeps that instead.
Firmware is told the numbers of the parts on the board, so that nothing has to be written
twice: `param window ratio 50%` of a part named `light` is `BOARD_LIGHT_WINDOW_PPM 500000` in
`board.h`. The name is made of part, parameter and unit, the value is an integer, rounded where
the unit is too coarse for it:

Parameters that the search behind a stop reads, or columns of these names; several sets are parted by `;`. What J020 and J021 say of a machine's
`stop` rests on them, so take them from the truth table of the datasheet:

| parameter | what the part does |
|---|---|
| `stops text "pressed"` | it is there to stop what it belongs to, and this stimulus presses it: without a promise for that `check` says J039 |
| `low-while-low text "Y: A B"` | holds its output `Y` low while `A` or `B` is low |
| `inverts text "Y: A"` | `Y` is always the opposite of `A` |
| `open-while-low text "VIN VOUT: ON"` | nothing flows between `VIN` and `VOUT` while `ON` is low, but through the diodes of its model |
| `keeps-apart text "GHA GLA; GHB GLB: MODE DVDD"` | never opens the transistors at `GHA` and `GLA` together, whatever its inputs have; nor `GHB` and `GLB`, unless `MODE` is joined with `DVDD`. Only for a chip whose datasheet promises that: two drivers in one case do not |
| `contacts text "COM NO: COIL1 COIL2"` | joins `COM` and `NO` only while there is a voltage between `COIL1` and `COIL2` |
| `releases voltage 2.4V` | the voltage of the coil below which these contacts have surely opened; 0.1 V if nobody says |
| `pumps text "VCP: VM CPL CPH"` | lifts `VCP` above `VM` by a pump of its own; the capacitors from `VCP` to `VM` and from `CPL` to `CPH` belong to it. Several outputs may stand before the colon: `VCAP GATE: VS` |
| `pumps-by voltage 13.5V` | by how much at the most: the absolute maximum of `VCP` above `VM`. Without it `pumps` says nothing |

| type | unit in the name |
|---|---|
| resistance | `OHMS`, or `MILLIOHMS` if it is not whole |
| capacitance, inductance | `PICOFARADS`, `NANOHENRIES` |
| voltage, current, power | `MILLIVOLTS`, `MICROAMPS`, `MILLIWATTS` |
| frequency, baud | `HERTZ`, `BAUD` |
| time, length, temperature | `MICROSECONDS`, `MICROMETRES`, `MILLICELSIUS` |
| ratio | `PPM`: 1% is 10000 |
| number | none, or `MILLI` for its thousandths if it is not whole |

The parameters of the microcontroller are there a second time as those of `CHIP`, such as
`BOARD_CHIP_HSE_HERTZ`, for its drivers do not know what the source calls it.

Resistors and capacitors tell their value alone, without the name of a parameter:
`BOARD_USB_RCC1_OHMS`. A microcontroller finds its own under `BOARD_CHIP_..` as well, whatever the
source calls it: `mcu: Stm32g431cb(hse: 8MHz)` is `BOARD_CHIP_HSE_HERTZ 8000000`. What only the simulated part can be, such as an older revision or a
clock that is off, is a `stimulus`.

Where a number stands in `pin`, `cell`, `rating`, `need`, `body` and `mass`, the name of a column may stand
instead. Parts of one family with the same pins are then one package:

```
part Mosfet {
    catalog "mosfets.csv"       # mpn,vds,vgs,id,height,..
    pin 1 G input absolute vgs
    pin 3 D passive max id
    rating { volts vds; amps id }
    body 2.9mm x 1.3mm x height
    ..
}
```

A cell holds a number with its unit or a range, `-12V..12V`; an empty one means that the document
says nothing, and the attribute, rating or need is absent for this row. Every row is read and checked, also
those that nobody uses. A part without `param` is asked for by its number: `Mosfet("AO3400A")`,
which needs the column `mpn`.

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
| `capacitor` | a b | `farads`, `esr` (0), `v_half` (0 = constant): voltage that leaves half of the capacitance, `floor` (0): share of it that stays at any voltage; `v_half` then halves the rest |
| `inductor` | a b | `henries`, `dcr` (0) |
| `diode` | anode cathode | `is`, `n` (1), `rs` (0), `cj` (0), `bv` (0 = none), `rbv` (1), `tc_v` (-2mV) |
| `nmos`, `pmos` | drain gate source | `vto`, `kp`, `lambda` (0), `rds` (0), `cgs cgd cds` (0), `body_is` (1e-12), `body_n` (1), `body_rs` (0.01) |
| `ldo` | in out gnd enable | `volts`, `dropout_ohms`, `limit`, `short` (0 = no foldback): limit into a short, `dropout_volts` (0), `iq` (0), `en_volts` (0 = works from 1 V on `in`), `out_ohms` (0.02), `line` (0.001), `soft_start` (0) |
| `switch` | a b | `ron` (0.05), `roff` (1e9), `closed` (0), `limit` (0 = none): what a load switch lets through at most, in either direction |
| `supply` | plus minus | `volts`, `ohms` (0.1) |
| `load` | plus minus | `amps`, `volts_min` (1) |
| `bridge` | high mid low | `duty` (0), `hertz`, `ron_high`, `ron_low`, `vf` (0.8) of the body diodes at 1 A, `dead` (0) in seconds, `on` (1): with 0 both switches are open |
| `pmsm` | u v w | `ohms`, `henries` from terminal to star point, `kt` in N m for each ampere of amplitude in the phases, `poles`: north and south, so twice the pairs |
| `dcmotor` | a b | `ohms`, `henries`, `kt` in N m/A, which is also V s/rad. A motor turns the one pin of its part that has `port NAME shaft { shaft PIN }`; its model says with `nh_inertia` what that weighs, and `param inertia` at the shaft, or `param rotor` before `param gear`, says it to those who write files |
| `npn`, `pnp` | collector base emitter | `is`, `bf`, `br` (1), `vaf` (0 = none), `rb` (0), `cbe` (0), `cbc` (0), `tc_v` (-2mV) |
| `opamp` | plus minus out vcc vee | `gain` (1e5), `gbw`, `slew` (0 = no limit) in V/s, `vos` (0), `ib` (0), `ohms` (10) of the output, `low` and `high` (0): how far it stays from vee and vcc, `amps` (0 = what `ohms` allows), `iq` (0) |
| `sense` | plus minus out ref vcc vee | the same with a `gain` that has to be given; `gbw` is its bandwidth times `gain`; `out` is measured from `ref` |
| `battery` | plus minus | `v0 v20 v40 v60 v80 v100`: without load at this charge in percent, `ohms`, `r1` and `c1` (0) in parallel behind them, `coulombs`, `charge` (1): share at the start, `charging` (1): with 0 it takes no current. The pin at which the plus comes out has to be `power-out` |

A value is a number, a parameter, a catalog column, or a stimulus of the part, in
which case it follows the stimulus while the simulation runs.

**`stimulus NAME START MIN..MAX [bench MIN..MAX] [[passing] [instrument] | differs] "what it means" [ask "what" "the same in Chinese" within ERROR] [hand "what a person does" "the same in Chinese"]`**
is what the world does to the part, or how one piece differs from the next. Scenarios set it,
and the red team turns it to both ends of the range. A sensor it turns back after a while. On any
other part the value stays from the first moment to the last, and the device has to keep all its
promises with it. So the range is that of the world, not that of a good day. The voltage of a supply
belongs down to 0 V, for it sags and is taken away, and a range of `-5V..5V` for a sensor is right
if somebody can turn it round: what lies beyond is never tried, and an attack that needs it ends as
`R007`. One called `connected` on a part of the harness is a plug: that is pulled and
put back in, and nothing is asked of the device in between. So is every other one of the harness that is
`passing`, which means that somebody does it now and then and undoes it: closes the program at the other
end of a cable, or holds a button there. Afterwards the device has to work again. An `off-board` battery is
treated in the same way, for people plug, turn round, empty and fill it. One called `turned` on a cell says
what comes out of it the wrong way round; without it the red team takes the full voltage for that, with the other sign.

`differs` is for what a sensor or a part of the harness was made with: how wide the slots of a disc were cut, how strong
a magnet is. Every piece has some value of the range, and keeps it. So all promises have to hold with each end from the
first moment to the last, and the attacks of the kind `tolerance` mix it with what resistors and chips differ by. Without the word
the red team takes a change for an event that comes and goes: while it lasts the device may say other numbers than
its scenarios promise, and that is a note (`R014`) and no failure. So write `stimulus slot 0.5 0.4..0.6 differs "share of the disc that is cut out"`,
but no `differs` for a temperature, a load or a hand. Other parts need no word: whatever can be set at a chip is taken this way.

START is a number, or a `param` with a number of its own that stands above the stimulus: `stimulus level volts 0V..100V`
begins at 24 V in `Adapter(24V)`, and at what `param volts voltage 12V` says where nothing is given.

`instrument` is what an instrument of the harness is told, such as the current of an electronic load. How
far it goes says nothing about the world: the red team turns it between the values that the scenarios
set, and where none sets it `R018` names it. A short that it makes is `passing instrument`: the device need not work
meanwhile, but afterwards.

`piece` says of a sensor, a switch or a part of the harness that every piece has a value of its own and keeps it: the slit of a
light barrier, the error of a load cell. `stimulus slot 0.5 0.4..0.6 piece "how far the slit is open"`: a scenario is written for
one of them, and the red team holds all its promises with either end of the range, alone and among the corners of `tolerance`.
Every other class of part has that without the word.

`bench` is what there is where finished boards are tested, for somebody may hold a light sensor
into the dark at home, but in a factory it lies under a lamp:
`stimulus lux 0 0..65535 bench 100..1000 "light on it"`. Good boards pass the production test
anywhere within it. For what one piece differs from the next in that is all that its maker still
calls good. Without `bench` it is the whole range, or, if a scenario changes the stimulus, only its
start value (`Q010`).

`ask` is for what is the same for every board on the bench and what a person there can measure:
the warmth of the air, not the error of one sensor. `test.py` asks for it once, in these words and
in the unit of the start value, and holds every number that follows it against the answer. Without
it a thermometer that is 10 K off passes, for some room is that warm. `within` is how far the
answer may be from what the part gets, for the instruments people have and for what differs
between them and the jig: more of it saves good boards, less finds sensors that are a little off.
All parts of a device that ask for the same name share one answer, and all that ask in degrees
share the warmth of the room.

`hand` is for what a person at the test bench can bring about: `hand "Hold the magnet {} away." "把磁铁放在
{} 外。"`. Where a scenario sets this stimulus, the operator reads these sentences, with the value for
`{}`, and the test goes on with what the scenario expects then. Without it the test ends there (`Q011`).

**`behavior "file.c"`** adds what circuit elements cannot express, written in C
against `nh_model.h`. `long` has 32 bits on Windows and 64 elsewhere: `int64_t` is the same
everywhere. **`driver`** lists the C files compiled into every firmware that has
this part, and the headers firmware includes to use them; headers that only the driver itself
needs lie beside it unnamed. A device that needs only the driver, because the button is on another board of the
machine, says `use switch/ts1187a` and includes the header. Both may name a file of a package that this one uses, so that
another button works like the one there is: `use switch/ts1187a` at the top, and in the part
`behavior "switch/ts1187a/contact.c" { symbol button }` and
`driver "switch/ts1187a/button.c" "switch/ts1187a/button.h"`. Such a model expects the names
of pins, elements and stimuli that its own part has. A model may also include a header of a
package that its own one uses, by the full name: with `use model/regmap` at the top a chip that
is a table of registers needs that table as `registers.csv`, `#include "model/regmap/regmap.h"`
and what its registers mean; the header says how, `sensor/tmp117` is an example. **`mcu { .. }`** makes the part a processor:
`isa rv32ec; flash 16KiB at 0x0; ram 2KiB at 0x20000000; startup "a.c" "b.c";
linker-script "x.ld"; include "fw"; cflags "-Os"; program "tool flash {image}" "programmer"`,
the last one for whoever tests the finished boards: a command that everybody can get, and
what one has to buy for it. `isa` is `rv32i` or `rv32e` with extensions, `cortex-m0plus`, or
`cortex-m4` or `cortex-m33`, both with floating point. With these three, start-up code includes
`cortex.h`, and the linker script ends with `INCLUDE cortex.ld`; both say in their first lines what
the package has to add.

Where the processor sees a part of its flash or RAM at a second address, `window 10KiB at 0x10000000
of 0x20005800` says so: 10 KiB from `0x10000000` on are those from `0x20005800` on. Code and data can
be linked for either address. `data-ram 64KiB at 0x10000000` is a second RAM of its own, in which no code runs;
`nh_soc.ram` gives its bytes behind those of `ram`. `cache 1KiB line 32 ways 32` names a cache between flash
and core: its size, the bytes of a line, and in how many places a line can stand. The line used least
recently makes room for a new one; `oldest-first` behind the numbers says that it is the one that came first. Instructions and what a
program reads from the flash both go through it, unless `data-cache 256B line 32 ways 8` names another one
for what is read. The model of the chip then says what a line costs that is not there (`nh_core_cache()`
and `nh_core_data_cache()` in `nh_cpu.h`). `cycles load 1 load-use 1 store 1 unit-load 4 unit-store 5 jump 2 branch 3 multiply-high 5
divide 3 divisor-zeros 1 unaligned 1 across 1 jump-use 1 fence 4 csr 4` says what the instructions of a RISC-V core take, measured on the chip or from its manual: `load` and
`store` in RAM, `unit-load` and `unit-store` at a register of the chip, `load-use` on top of a load if the next
instruction needs what was read, `divisor-zeros` on top of a division for every zero bit in front of the first one of
the divisor (without its sign), `unaligned` on top of a load or store in memory that reaches into a second word, `across` on top of a jump, a taken branch or a return to an instruction of 4 bytes that begins in the middle of a word, `jump-use` on top of an instruction right in front of a jump through the register that
it writes, `branch` for one that is taken, `csr` for a register of the core that the
standard names, but for `mscratch`, which takes 1. What is not said there takes 2 cycles if it is a load or store, 3 if it is a jump or a taken
branch, and 1 otherwise; so do all instructions without `cycles`. Without `unaligned` an access at an address
that is no multiple of its bytes raises an exception. `rewritable 8KiB`
is how much of the flash behind the program the program itself may change, in pages of 1 KiB that
differ from what the chip was flashed with. Every simulated device has room for so many, so name what the
drivers of the package need for settings, not the whole flash.

A package without parts, a library for firmware, says `driver "foc.h" "foc.c"` beside `package` and `brief`. Whoever
has it behind `use`, directly or through another package, gets these files.

**`function`** lists what a microcontroller can do on which pins:

```
function pwm out {
    map PD2 TIM1 channel 1 { remap TIM1 0 }
    map PC6 TIM1 channel 1 { remap TIM1 1 }
}
```

Where every signal has its own choice of pins, the map lists them for each role, the best first,
and `any` stands for the pins that `function out` lists:

```
function uart tx rx {
    map USART1 { tx PA9 PB6; rx PA10 PB7 }
}
function i2c sda scl {
    map SOFT1 { sda any; scl any }
}
function out pin { map { pin PB2 PB1 PA0 } }
```

Two functions can coexist if they use different pins, do not claim the same
channel, and agree on every `remap` field both mention. `attr NAME 1` in the block of a
`map` hands anything else on to the firmware, such as `attr complementary 1` for the
inverted output of a timer. `function adc in against VDDA { .. }` names the pin whose voltage the converter compares its inputs
with; without it the chip has a reference of its own, or nobody knows (C069).

**`need`** states what the datasheet demands around the part: `decoupling PIN 100nF
within 3mm`, `pull-up PIN 10k`, `pull-down PIN 10k`, `access PIN`,
`idle A B 200mV` (while nobody sends on the bus, resistors hold the first so far above the second; judged
in a machine), `polarity PLUS MINUS 1V` (the first never more than 1 V below the second; without a number never below),
`diode GND to SW under VIN` (a step-down converter whose second switch is a diode outside, which blocks what `VIN` gets; `diode SW`
for a step-up converter, from there to its output),
`limit IN OUT by ISET 5.1kV..8.5kV` (the resistor at ISET limits what goes from IN to OUT to so many volts over it;
C024 holds it against what is behind),
`tie TEST GND` (on the net of the other pin, straight or through a resistor). A capacitor between two pins, for a
charge pump or a driver of the upper transistor, is `decoupling CP to CN 100nF`. Behind the value stand
`at-most 10uF`, for all capacitors between the two ends together, and `esr 5mohm..200mohm`,
the series resistance with which the part does not swing. `volts 16V` is the rating that the datasheet asks for: without it
the capacitor that is added bears twice what its nets have, and those of a charge pump tell too much. A crystal says
`load X1 X2 12pF`: the capacitance between its ends with which it swings at its frequency. A chip that can run
from one says `crystal XI XO hse`, after `param hse frequency 0Hz`: with `hse: 8MHz` no function gets the two pins any
more, and there has to be a crystal of that frequency between them.

**`rating`** holds what the part survives: `watts volts amps peak-amps`, `surge 8.3ms` (`peak-amps` is the surge current of a
rectifier, tested with half a sine wave so long: a shorter pulse may be higher, see S003), `theta-ja 180C/W`,
`theta-jb 0.8C/W` (from the chip to the copper below the pads: theta-JB of the datasheet, or
theta-JC of the side with a die pad that is soldered down), `junction -40C..125C`, `ambient -40C..85C`, `charge-ambient 0C..45C` (of a cell: where it may be charged), `esd-hbm 2kV` (a charged person touches a pin of
the bare part) `standoff 5V` (of a surge clamp: the highest voltage at which it does nothing), `gate 20V`
(how far the gate of a field-effect transistor may stand from its source, either way: C073, S003), `base 6V` (how far the
base of a bipolar transistor may be pulled backwards against its emitter: S003), `esd-contact 8kV` (a protected contact, IEC 61000-4-2),
`esd-bus 12kV` (the same discharge into the pins of a transceiver for wires that lead outside, those that may go below -1 V: they bear it
themselves and protect nothing beside them) and
`leaks 0.22uA..40uA` (what a typical diode lets through backwards at some 5 V, at 25 °C and at 100 °C: C072).
A connector says with
`wires 0.32mm2..2.1mm2` what copper its contacts hold, or those of the plug that belongs to it; `check` compares the cables of a
machine with it (J001).

**`source`** says where to buy it. `lifecycle` is `active`, `not-recommended` or `obsolete`.
What the assembly line does with it: `basic` stands on the line already, `standard-only`
needs the dearer line, `by-hand` is soldered afterwards. Everything else with an `lcsc`
number needs `cpl ANGLE [at X Y] [seen]`: how far the assembler's drawing has to be turned,
counter-clockwise and seen from above, to lie on this footprint, and where its middle is then.
With pin 1 at the upper left here and at the lower left there, that is `270deg`. `seen` says
that somebody has held this very number against the assembler's preview and found it right,
`alike` that this was so for a part which the assembler draws alike. `look-for "..."` tells
the person who compares the preview what a mistake looks like, `bake` has the part dried
before soldering, `fitting "..."` says what to mind when it is soldered by hand.
Beside `source`, not inside it, `accessory 2 "what it is" { .. }` names what has to be bought along with
the part, in the words of `source`.

**Footprints** are drawn in millimetres, y up, seen from above:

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
    keepout 6mm x 2mm at 0mm 0mm vias      // no vias here
    keepout 6mm x 9mm at 0mm 20mm through  // no copper at all, on no layer: for an antenna
    courtyard 11mm x 8mm at 0mm 1.5mm      // room it needs on the board
    silk -4mm -2mm to 4mm -2mm
    pin1 -3mm 5mm                          // a dot beside pin 1 or the cathode
    body 9mm x 7.3mm x 3.2mm leads 1mm     // where it differs from the part's
}
```

A pad is `rect`, `roundrect`, `oval` or `circle`, which takes one diameter (`circle 1.7mm at ..`), and one that ends with `no-paste` gets no
solder paste. A `keepout` without a word keeps all copper from the side on which the part lies and from the
layers inside; the copper of the other side stays. `through` clears that as well, and no part can stand there.
`hole 1mm x 2mm at 0mm 0mm` is a slot. A part that nothing is wired to, such as a bracket or a strap, has no pins and a
footprint of holes only; what hangs above the board says so in its `body`, and lower parts may stand under it. A line of `silk` is 0.15 mm wide unless
it ends with a `width 0.2mm` of its own.

Rows and grids are drawn in one line, counted counter-clockwise from the upper left:

| | |
|---|---|
| `dual 20 pitch 0.65mm span S lead T x W` | two rows |
| `quad 48 pitch 0.5mm span S lead T x W` | four rows; not square: `quad 12 x 7 .. span 5mm x 3.5mm`, pins at the left and at the bottom, spans across and up |
| `sot 5 pitch 0.95mm span S lead T x W` | three on the left, two on the right; `sot 3`: two and one |
| `sot 4 pitch 2.3mm span S lead T x W tab 2.9mm..3.1mm` | all but the last on the left, that one wide on the right |
| `grid 8 x 6 pitch 0.5mm pad 0.25mm without A1 B2` | round pads in columns and rows, `A1` at the upper left |

`span`, `lead` and `tab` are what the drawing of the case says, with its tolerances: from the
end of one lead to that of the opposite one, `5.8mm..6.2mm`; the length that touches the board
and the width, `0.4mm..1.27mm x 0.31mm..0.51mm`. The pads follow from IPC-7351, density level N.
`flat` instead of `lead` is for leads that end with the case, as those of a QFN. If the
datasheet has a land pattern, take that one: with `pad 1.5mm x 0.4mm` instead of `lead` the
pad has this length and width, and `span` is between the centres of the pads. Another
shape than `roundrect` stands at the end.

`thermal 49 5.2mm x 5.2mm vias` is the pad below the case. Its paste is printed through windows
that cover 60% of it, one for about every 1.6 mm, and with `vias` there is a plated hole of
0.3 mm wherever the gaps between the windows cross. All of that can be said:
`thermal 49 5.2mm x 5.2mm at 0mm 0mm paste 3 x 3 cover 50% vias 4 x 4 pitch 1mm drill 0.2mm`.
The holes belong to the pad and are covered by the mask on the other side.

A `footprint` beside the parts, not in one, can be shared: `footprint "SOIC-8"` without a block
takes the one of this name from the same package or from one that is used.

Without `courtyard` it is the pads and the body with half of the board's `part-gap` around them; a
body that stands 0.5 mm or more above the board leaves room for flat parts below it, and there each unplated hole takes
only its own room.

**`mount { .. }`** says what a solid must look like where the part sits: holes and forms as in
"Parts that carry load", without `in`, seen from outside with the middle of the part at 0 0 and z
pointing out of the material: `mount { hole collar 22mm depth 2mm; hole screws 3.2mm through grid 2 x 2 by 16mm x 19mm }`.

**Mechanics:** `body W x D x H [at x y z] [leads L] [color "#rrggbb"]`, where z is the gap
between board and body and `leads` how far its wires reach down from the surface it stands
on, required for plated holes; and `opening plug|window|button|light|vent|sound W x H [at x y
z]`, what the enclosure must leave open. Its middle is given like that of a pad, with z above
the surface that the part stands on. That of a `plug` is in the wall, H high and z its
middle; all others are in the lid, seen from above, and z is the height of what lies below
them. Holes for buttons, lights and sound are round, as wide as the smaller of W and H.
A package of a sensor, a display, a lamp, a switch or a sounder without one says why in a line `// No opening: ..`; else the
case would be closed over it without a word.
Except below a `plug`, no other part may stand under the opening that is higher than its z:
it would hide what looks out there. `plugged 9.6mm` at the end of a `plug` says how far the plug that belongs there
stands out from that middle when it is in, without its cable: `fab` then gives the size with it. A wide opening therefore pushes even the capacitor of the
part itself away.

**Modules** bundle parts, wiring and layout knowledge:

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

A module may also have a `value` or a `harness` as a device does; its `layout` holds only
`place`.

A module's port is a net of the module, or an interface that lists its roles. Its
parameters may stand wherever the module writes an argument, even as the label of a
function. From outside: `usb: UsbInput(limit: 1A)`, `usb.vbus`, `usb.cable`, `usb.rcc1`.
