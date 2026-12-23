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
| `T` | files and tools around Nihilo |

## Source text

### L001 - A string is not closed

Strings end on the line they start on. Write `\n` for a line break.

### L002 - Unknown escape

Known are `\n`, `\r`, `\t`, `\0`, `\"` and `\\`.

### L003 - Not a number

A number starts with a digit and may end with a prefix and a unit: `10k`, `4.7uF`,
`-20C`, `115200baud`, `0x44`. A name that starts with a digit needs quotes, except
inside a package path.

### L004 - Unexpected character

The language has no such symbol. Comments start with `//`.

### L010 - Something else was expected here

The message names what would fit. Usually a missing `:` in `name: Type`, or a wire
that ends with `--`.

### L011 - `}` without `{`

A block was closed twice, or its opening brace is missing.

### L012 - `{` is never closed

The span points at the brace that was left open.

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

A device without a ground net, a file without a `device`, a model element without a
parameter that has no default.

### E023 - A package refers to a file that is missing or malformed

Catalogs are CSV with a header line; models and drivers must lie in the package
directory.

### E030 - Unknown type

No package in use defines this part or module. `nihilo explain Sht40` finds the
package of a type; add its `use` line.

### E031 - Wrong parameters

The part or module has no such parameter, or needs one that was not given.
`nihilo explain` lists them with defaults.

### E032 - Not on stock

The catalog has no row with these values. The message names the nearest ones.
Nihilo does not invent part numbers: choose a stocked value, or add a row to the
catalog of a package of your own.

### E040 - No such part, pin, net or function

Paths are written from the device down: `usb.ldo.VIN`. Pins carry the names of the
datasheet; `nihilo explain` lists them.

### E041 - Defined twice

Names are unique within a device or module, types within a project. A project has one
`device`.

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
with ground. The message lists the wire that closed the loop.

### E060 - The microcontroller cannot do this

No assignment of pins and peripherals satisfies all functions at once. The message
names the smallest group that conflicts. Drop a fixed pin (`out: PD2`), move a
function to another kind (`out` instead of `pwm`), or choose a larger chip.

### E061 - Nothing in the device can power this part

`nihilo add` compared the operating range of the part with every supply. Add a
regulator, or choose a part for a voltage the device has.

### E070 - This scenario makes no sense

It has no duration, addresses a node it does not have, or its window ends before it
begins.

### E071 - A step comes too late

It lies after the end of the scenario and will never happen.

### E080 - Nothing to vary

`vary` needs a part with a catalog and a range that holds at least two stocked
values.

## Additions

### I001 - Added a decoupling capacitor

The datasheet asks for one at this pin. Yours counts instead if it connects the same
two nets, has at least half the value, and is placed `near` that pin.

### I002 - Added an I2C pull-up

Sized so that the edges meet the standard at the bus speed with the capacitance of
everything on the bus, without asking more current of a pin than it can sink.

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

A declared supply has consumers but no source: no regulator output, no connector, no
battery.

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
may draw extra current.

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

Its input is too low for the output, its output does not match the declared net, or
the device needs more than its limit.

### C025 - The regulator gets too hot

The heat is (input - output) x current. Lower one of them, or take a package with a
better path into the board. The estimate uses the thermal resistance of the
datasheet; `nihilo fab` computes it for the real board.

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

## Files and tools

### T001 - A file could not be read or written

The message carries the reason given by the operating system.
