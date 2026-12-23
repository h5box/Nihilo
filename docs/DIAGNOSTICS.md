# Diagnostics

Everything Nihilo complains about carries a code. The code is stable, the wording
is not. `nihilo explain C013` prints one section of this file. With `--json` a
diagnostic is an object with `code`, `severity`, `message`, `span`, `subject` (paths
of the parts, pins and nets concerned), `help` and `data` (the numbers behind the
message).

An error stops the stage that follows. A warning does not, but it is a claim that
something is probably wrong, not a matter of style. Notes tell what was decided for
you.

| prefix | stage |
|---|---|
| `L` | reading source text |
| `E` | names, types, packages, pin assignment |
| `I` | what inference added |
| `C` | static laws, `nihilo check` |
| `S` | firmware build and simulation |
| `F` | layout: placement, routing, rules, cost |
| `M` | enclosure and jig |
| `P` | heat, copper, edges, emissions |
| `R` | red team |
| `D` | decompiling |
| `T` | files and tools around Nihilo |

## Source text

### L001 - A string is not closed

Strings end on the line they start on. Write `\n` for a line break.

### L002 - Unknown escape

Known are `\n`, `\r`, `\t`, `\0`, `\"` and `\\`.

### L003 - Not a number

A number starts with a digit and may end with a prefix and a unit: `10k`, `4.7uF`,
`-20C`, `115200baud`, `0x44`. Names start with a letter.

### L004 - Unexpected character

The language has no such symbol. Comments start with `//`.

### L010 - Something else was expected here

The message names what would fit. Usually a missing `:` in `name: Type`, or a wire
that ends with `--`.

### L011 - `}` without `{`

A block was closed twice, or its opening brace is missing.

### L012 - `{` is never closed

The span points at the brace that was left open.

### L013 - Nested too deeply

Blocks, lists and brackets may lie 64 levels deep in each other. Nobody writes that on
purpose; look for a brace that was meant to close.

## Project and packages

### E001 - No project here, or one too many

Commands look for `nihilo.toml` in the current directory and above it. `nihilo init`
creates one, but not where one exists.

### E002 - `nihilo.toml` is not valid

It needs a `[device]` section with a `name`. See the beginning of the language
reference for all fields.

### E003 - `nihilo.lock` is not valid

Nobody should edit this file. Delete it and run `nihilo check`; Nihilo then assigns
pins afresh, so compare the result with a board that already exists.

### E010 - Nothing by that name

There is no such package, or it is damaged. `nihilo add` without arguments lists all
packages. A project's own packages live in `packages/`.

### E012 - A package changed

Its content is not what `nihilo.lock` remembers. Simulation, layout and prices may
differ from earlier results; run them again before relying on them.

### E013 - The lock file is out of date

Reported with `--locked` only. Run `nihilo check` without it and commit
`nihilo.lock`.

### E020 - This statement does not belong here

The message says what the place accepts. Parts and wires go into `device`, virtual
parts into `harness` inside it, geometry into `board`.

### E021 - Wrong argument

A value of another kind was expected, such as a voltage instead of a time, or an
argument is missing or one too many. Types of parts and modules start with a capital
letter.

### E022 - Something required is missing

A device without a ground net, or with two that nothing connects; a file without a
`device`; a model element without a parameter that has no default. In a package also: an
input without a `supply` or thresholds in volts, plated holes without the length of the
`leads`, a machine-placed part without `cpl`.

### E023 - A package refers to a file that is missing or malformed

Catalogs are CSV with a header line; models and drivers must lie in the package
directory.

### E030 - Unknown type

No package that this file uses defines this part or module. Every file has its own `use`
lines, packages included. The message names the package if there is one; `nihilo explain
Sht40` finds it, too.

### E031 - Wrong parameters

The part or module has no such parameter, or needs one that was not given.
`nihilo explain` lists them with defaults.

### E032 - Not on stock

The catalog has no row with these values. The message names the nearest ones.
Nihilo does not invent part numbers: choose a stocked value, or add a row to the
catalog of a package of your own.

### E040 - No such part, pin, net, function or scenario

Paths are written from the device down: `usb.ldo.VIN`. Pins carry the names of the
datasheet; `nihilo explain` lists them.

### E041 - Defined twice

Names are unique within a device or module, and types within a package. Two packages may
define the same type as long as no file uses both. A project has one `device`, a part one
place on the board, and a function label one meaning.

### E042 - These ends do not fit together

A whole interface meets a single wire, or two interfaces of different kind. Name one
wire, as in `mcu.i2c(bus).sda`.

### E043 - It has no way through

Only parts with two obvious ends can be a link of a chain. For others name the pin or
port: `mcu.VDD`, `usb.vbus`.

### E044 - Real and simulated parts got mixed up

Parts of class `harness` exist only in simulation and only inside `harness { .. }`;
real parts only outside.

### E050 - Two supplies are shorted

The wires connect two nets that were declared with different voltages, or a supply
with ground. The place shown is the wire that brought them together.

### E060 - The microcontroller cannot do this

No assignment of pins and peripherals satisfies all functions at once. The message
names the smallest group that conflicts. Drop a fixed pin (`out: PD2`), move a
function to another kind (`out` instead of `pwm`), or choose a larger chip.

### E061 - Nothing in the device can power this part

`nihilo add` compared the operating range of the part with every supply. Add a
regulator, or choose a part for a voltage the device has.

### E062 - A function moves to other pins

The pins in `nihilo.lock` no longer work, because the source now needs one of them for
something else. A board that was built with the old ones does not run the new firmware. To
keep a function where it is, fix its pin (`out: PD2`) and let the other one give way.

### E063 - Two outputs share a timer

They always have the same frequency, that of the latest call. Harmless for lamps, not for
a sounder beside a motor. The chip has no free timer for these pins; free one, or leave it.

### E070 - This scenario makes no sense

It has no duration, addresses a node it does not have, looks at a moment after its end or
at an empty window, or counts edges on a net that no input listens to.

### E080 - Nothing to vary

`vary` needs a part with a catalog and a range that holds at least two stocked
values.

## Additions

### I001 - Added a decoupling capacitor

The datasheet asks for one at this pin. Yours counts instead if it connects the same
two nets, has at least half the value, and is placed `near` that pin.

### I002 - Added an I2C pull-up

Sized so that the edges meet the standard with the capacitance of everything on the bus,
without asking more current of a pin than it can sink: at 400 kHz, or at 100 kHz where
that is all the bus allows. The firmware finds the speed as `BOARD_.._HERTZ`.

### I003 - Added a pull resistor

The pin must not float and nothing else held it.

### I004 - Added a level shifter

A driver's voltage is too high or too low for the input it is wired to.

### I005 - Added a test point

The factory needs to touch supplies, the programming pin and the serial port. Say
`test-points none` in `board` to do without, and lose the electrical test.

## Static laws: supply

### C001 - A pin is left open that must not be, or wired that must not be

A part without supply or ground does nothing; some pins must be tied to work at all;
some must stay free because the maker uses them.

### C002 - A net or part leads nowhere

One pin alone on a net, or a part without wires. Harmless on its own, but nearly
always a wire that was forgotten or misspelt.

### C003 - Supply outside the operating range

The part may work, or not, or only when warm. Feed it from another supply.

### C004 - Beyond the absolute maximum

The part is destroyed or its life is cut short. Nothing in simulation will be
kinder.

### C005 - Unknown supply voltage

The pin hangs on a net without declared voltage, so its limits cannot be checked.
Declare the net: `net V3V3 3.3V`.

### C006 - Nothing feeds a net

Something hangs on a supply that has no source: no regulator output, no connector, no
path from another supply. Usually the port of a module was never wired, as in
`buzzer.vcc -- V3V3`.

## Static laws: signals

### C007 - Two outputs on one net

Whenever they disagree they short each other. Use open-drain outputs with a pull-up,
or a buffer that can be switched off.

### C008 - An output is shorted

A push-pull output is wired straight to a supply or to ground.

### C009 - The high level is too low

The highest voltage this net can reach is below what the input is guaranteed to read
as high. It may work on the bench and fail in the field. Power both sides from the
same supply, or let inference add a level shifter by wiring them directly.

### C010 - Overvoltage at an input

The net can rise above what the pin survives. A divider or a level shifter helps; a
series resistor alone limits the current but not the voltage.

### C011 - A floating input

No output, no pull resistor and no wire defines its level. It will pick up noise and
may draw extra current. An input that is not needed goes to a supply or to ground.

### C012 - Two targets answer to one I2C address

Change the address if a part offers that, use another bus, or another part.

### C013 - Pull-ups are missing or wrong

Without pull-ups an I2C bus never goes high. Too large ones make the edges too slow,
too small ones overload the pins. `data` holds the permitted window. Modules often
bring their own pull-ups; several in parallel may be too strong.

## Static laws: load

### C020 - Too much for a diode or LED

The current through it exceeds its rating, or a clamp conducts permanently. Choose a
larger series resistor or another diode.

### C021 - Too much for a pin

What hangs on this pin needs more current than it may deliver. Switch the load with a
transistor.

### C022 - Too much power in a resistor

It would run hotter than its rating allows. Take a larger resistance or package.

### C023 - Too much voltage for a capacitor

Ceramics should see at most half of their rated voltage or they lose most of their
capacitance; above the rating they fail short. Ask for more: `Cap(10uF, volts: 25V)`.

### C024 - The regulator cannot do this

Its input is too low for the output, or its output does not match the declared net. A
warning means that it could not carry all of `limits { supply-current .. }`; whether all of
it goes this way, only `nihilo sim` can tell.

### C025 - The regulator may get too hot

The heat is (input - output) x current, here with all of `limits { supply-current .. }`.
Lower one of them, or take a package with a better path into the board. The estimate uses
the thermal resistance of the datasheet; `nihilo sim` knows the real current and `nihilo
fab` the real board.

## Static laws: board and enclosure

### C030 - The outline cannot be made

Too small, corners rounder than the board, or a hole that breaks through the edge.

### C031 - The board is too full

Above three quarters routing gets hard, above one the parts do not fit. Enlarge
`size`, or put parts on the solder side with `place .. bottom`.

### C032 - The enclosure exceeds the limit

`limits { size .. }` is the outer size. Walls and gaps count; so does the tallest
part.

### C033 - A connector is not at an edge

Its plug could not get in. Place it: `place usb.j edge bottom`.

### C034 - Something reaches deeper than the enclosure

The leads of a through-hole part, or a part on the solder side, need more room than `below`
gives in `enclosure`. Leads count from the surface the part stands on, less the thickness of
the board.

### C035 - Two fixed parts are in each other's way

Or one stands on a screw, or does not fit inside the edge. A part needs its courtyard on its
own side and room around its plated holes on both. Bodies may overlap where 0.3 mm of air
remains between them, as under a display on a pin header, unless the lower one needs an
opening in the lid. `data` holds the room each part takes, in board coordinates.

### C036 - Nothing holds the enclosure together

The screws go through the floor and the board into the lid, so the board needs at least two
holes.

### C037 - Finer than a factory can make it

A value in `rules` is below what the reference factory promises. The table is in
[FAB.md](FAB.md).

## Static laws: purchase

### C040 - Discontinued, or about to be

The maker no longer recommends or makes the part. Do not start a design with it.

### C041 - No part number or no price

The part cannot be ordered, or the cost limit cannot be proven. Complete `source` in
its package.

### C042 - Not made for these temperatures

The ambient range in `limits` exceeds what the part is rated for.

### C043 - The parts cost too much

The bill of materials alone is above `limits { cost .. }`, at the prices for the
quantity given there. `nihilo evolve` with `minimize cost` finds cheaper values;
usually a different part is needed.

### C050 - Firmware and microcontroller do not match

A microcontroller without firmware, firmware without a microcontroller, or more than
one microcontroller in a device. Split the latter into devices and simulate them
together with `nodes`.

## Firmware and simulation

### S001 - An expectation did not come true

The scenario promises something the simulated device did not do. The message has what
was seen instead. Look at the nets involved (`nihilo sim NAME --wave NET`) and at what the
device says on its console. Change the expectation only when it is wrong, and say so.

### S002 - A part reports a fault

The model of a part saw something its datasheet forbids: a bus clocked too fast, a
command sent too early, a timing that was not kept. The real part may work, now and then.

### S003 - Beyond a rating

During a run a pin or a part was driven beyond the absolute maximum of its datasheet:
voltage, current, current through the protection of a pin (5 mA where the datasheet says
nothing), heat, or the temperature of the chip on the hottest day that `limits { ambient .. }`
allows. Each is reported once, for the run in which it was worst.

### S004 - More supply current than allowed

The average over a scenario exceeds `limits { supply-current .. }`.

### S005 - The stack runs into the data

RAM holds the static data at its lower end, and the stack grows down from its upper end.
In this run they met. What happens then depends on what was overwritten.

### S006 - An input at a level nobody guarantees

The voltage of an input went back between `vih` and `vil` and returned without the input
switching. The simulated chip took it well; the datasheet does not promise that another
piece does. Typical causes are slow edges, noise coupled into a long wire, a weak driver.

### S010 - C code does not compile or link

Message and place come from clang. Firmware may use the freestanding headers (`stdint.h`,
`stdbool.h`, `stddef.h`), `hal.h`, `board.h` and the drivers of the packages in use; there
is no C library. The same code is used for the behavioural model of a package.

### S020 - The simulation cannot go on

The equations of the circuit have no solution at this moment, whatever the step. The
message names the nets. Usual causes are two ideal sources against each other, or an
element with an absurd value.

## Layout, enclosure, physics

### F001 - The parts do not fit on the board

There is no arrangement that keeps the parts, screws and wishes of the source clear of each
other. Make the board larger, allow parts on the solder side (`place .. bottom`), or give up
a wish that takes room.

### F030 - Dearer than the limit

One device at the quantity in `limits` costs more than `limits { cost .. }` allows: parts, bare
board, assembly, enclosure and screws, as docs/FAB.md adds them up. Setting up the line is
shared by all pieces, so small quantities are expensive.

### F040 - The package is not what was verified

`nihilo deploy` found no package, a file that differs from the manifest, or a source that was
changed after the package was made. Run `nihilo fab` again.

## Reading boards back

`nihilo decompile` tells with these what it could not read, what it assumed and what is left to
answer. The same places are marked in the new source: `ASSUMED` where something was taken for
granted, `QUESTION` where only somebody who knows the old device can say.

### D001 - There is no board in these files

At least the copper of both sides, the outline and the drill files are needed, as Gerber and
Excellon. A placement list and a bill of materials tell which parts they are for.

### D002 - A file cannot be used

It is damaged, locked, packed with a program whose archives are not read here, or far larger than
a file of a board. ZIP archives are unpacked, others have to be unpacked first. A table made with
an office program has to be saved as CSV.

### D003 - Files that were not used

They are neither factory files nor firmware, or nothing tells which layer they are. If one of them
matters, give it the name that its layer usually has: `.GTL` and `.GBL` for copper, `.GTS` and
`.GBS` for the solder mask, `.GKO` for the outline, `.DRL` for holes.

### D004 - A layer is missing or not clear

Two files claim to be the same layer, or none is a layer that is needed. Without copper or holes
the board is refused, because its nets would be wrong. Without the solder mask the pads are taken
from the copper, without the outline the size is a guess, without the silkscreen directions cannot
be checked: the message says what it costs.

### D005 - More than two layers of copper

Boards with inner layers cannot be read back yet. The list of nets without them would be wrong, so
they are refused, not ignored.

### D006 - A file cannot be read to its end

It is cut off, or holds something that the format does not have. Copper and holes have to be
complete; the message names the line. Get the file again from where it came.

### D007 - Holes that do not fit the copper

The holes should meet the pads. If the file does not state its unit or format, or counts from
another corner, that is found out and noted. If nothing makes them fit, the file belongs to another
board or to another version of this one. A hole without plating has to keep away from copper: where
it does not, a screw may join nets, and a track may be cut.

### D008 - An outline or hole that Nihilo cannot make

A board is a rectangle, with round corners if wanted, and holes for screws are M2, M2.5 or M3.
Whatever else the old board has - another shape, cut-outs, slots, several boards in a panel - is
named here and not in the source. Several boards beside each other are refused: give the files of
one.

### D009 - Copper and names of nets contradict each other

The files give names to pads, and the copper joins pads of different names, or does not join those
of one name; or a ground pin is cut off from the other grounds. The source follows the copper. Look
at the place on the old board: a layer may be damaged, or the old board has a mistake.

### D010 - A listed part has no pads

The list names a part, but where it should be there are no pads, or nothing says where that is.
The list may belong to another version of the board. The part is missing in the source. So is what
goes with another part and has no pads of its own, such as the socket `U3-1` of `U3`: name it in the
package of that part as an `accessory`.

### D011 - Pads that are on no list

Parts soldered by hand are often on no list. Where the pads can only be those of one part of the
registry, that part is assumed. Other pads become a part of the project's own, so that no wire gets
lost; what it is has to be said in its package.

### D012 - A part that the registry does not know

It got a package of its own below `packages/`: the pads as they are on the board, the pins with the
names that the files give, and what the lists say about it. What the pins do, which voltages they
bear and what the part contains nobody can read off a board. Answer the questions in the package
from the data sheet, or replace it by a part of the registry (`nihilo parts`). A part with pads on
both sides of the board, such as an edge connector, becomes two, one for each side.

### D013 - Value, number and pads do not fit together

A part number stands for another value than the list says, for a part with other pads, or two lists
disagree. The number may be wrong, or the list may belong to another board.

### D014 - Direction or side of a part is not certain

The pads look the same after a turn, or from the other side of the board, and neither list nor
silkscreen decides. Compare the marked parts with the old board: a diode, a chip or a socket the
wrong way round does not work.

### D015 - The placement list and the pads disagree

Positions are matched with the pads whatever unit, corner and side the list counts from. If only
few match, the list belongs to another board. If a single part is listed on the other side, the pads
count.

### D016 - An assumption

Something that the files do not say was taken for granted: which net is the ground, which pads
belong together, that an image of firmware is meant for this board. The message says what. Pads
are taken for one part if they lie around its place on the list, look alike and are found around
all parts with the same footprint. Where that is not convincing it is a warning, and the package
of the part asks. Gerber files with X2 attributes name the part of every pad.

### D017 - Compiling adds a part

A data sheet asks for a part that the old board does not have, such as a capacitor next to a supply
pin, and Nihilo adds it on its own. The new board would not be like the old one, which may be an
improvement. `nihilo check` names the reason.

### D018 - The source does not say what the board says

The new source was compiled and compared with the board, and there is a difference that the
language cannot express. Correct the source by hand at the place that is named.

### D019 - Firmware that cannot be used

A file looks like an image for a microcontroller but is damaged or too large, or there are several
different ones. An image is an ELF, Intel HEX or raw binary file (`.bin`).

### D020 - Texts on the silkscreen

Texts in the letters of Nihilo are read exactly. Those of other programs are read if they look alike
enough, and marked, because `O` and `0` are easily confused. The language prints on the component
side only.

### D021 - A board without pads

Pads are copper that the solder mask leaves open, and none was found. Either the layers of the mask
are wrong, or the board is all copper, like an antenna or a filter for microwaves: what such a board
does lies in the shape of its copper, which the source has no words for.

## Attacks

### R001 - An attack did more harm than it may

The device did not survive as well as it has to: most attacks may disturb it for a moment, but
it has to recover by itself, and nothing may be damaged. `nihilo redteam NAME` repeats a single
attack and shows its waves.

## Files and tools

### T001 - A file could not be read or written

The message carries the reason given by the operating system.

### T010 - clang is missing

Nihilo compiles firmware and simulations with clang and lld, version 18 or later; older
ones do not know the smallest RISC-V cores. Install them, or let the environment variable
`NIHILO_CLANG` name the program.

### T011 - Interrupted

Whoever started the command no longer waits for its result.
