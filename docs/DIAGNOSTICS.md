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
| `J` | machines: cables, supplies, joints |
| `S` | firmware build and simulation |
| `F` | layout: placement, routing, rules, cost |
| `M` | enclosure and jig |
| `P` | heat, copper, edges, emissions |
| `R` | red team |
| `H` | hazards: what happens when one part breaks, `nihilo faults` |
| `Q` | production test |
| `D` | decompiling |
| `B` | bodies and joints |
| `T` | files and tools around Nihilo |

## Source text

### L001 - A string is not closed

Strings end on the line they start on. Write `\n` for a line break.

### L002 - Unknown escape

Known are `\n`, `\r`, `\t`, `\0`, `\"` and `\\`.

### L003 - Not a number

A number starts with a digit and may end with a prefix and a unit: `10k`, `4.7uF`,
`-20C`, `115200baud`, `0x44`. Names start with a letter; only pins and pads may be called
`1B` or `3V3`, behind a dot and in the definition of a part.

### L004 - Unexpected character

The language has no such symbol. Comments start with `//`.

### L010 - Something else was expected here

The message names what would fit. Usually a missing `:` in `name: Type`, or a wire
that ends with `--`. `mcu.uart(serial)` by itself is no statement either: a wire has two ends, `mcu.uart(serial).tx -- link.P2`.

### L011 - `}` without `{`

A block was closed twice, or its opening brace is missing.

### L012 - `{` is never closed

The span points at the brace that was left open.

### L013 - Nested too deeply

Blocks, lists and brackets may lie 64 levels deep in each other. Nobody writes that on
purpose; look for a brace that was meant to close.

### L014 - This cannot be repeated

`repeat n 1..60 { .. }` writes its block sixty times, with 1 to 60 for `$n`. It needs a name, two whole numbers of which the second is not the smaller one, and a block, and writes
no more than 10000 times. In the block `lamp$n` and `lamp$n+1` are names, `$n` and `$n*400mm-10mm` numbers; a text in quotes stays as it is. `evolve` cannot give a value to a
single part that `repeat` has made: write that one out.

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

"It has format 2" means that a newer program wrote it. Renew yours instead of deleting the file.

### E004 - The command line cannot be read

An option or a command that does not exist, or a value it does not take. With `--json` the
answer is an object like any other; `nihilo sim --help` lists what `sim` takes. The exit code
is 2, not 1 as for a device with errors.

### E005 - A file of another program cannot be taken over

`nihilo import` reads symbols and footprints of KiCad 6 and newer and the `.model` lines of diodes and of bipolar
transistors. The message says what the file has that a package cannot hold, such as a pad that is turned by 45 degrees or a
`.subckt`. Change it there, or write that line of the package yourself: docs/PACKAGES.md.

### E006 - Written for a later Nihilo

`nihilo = 2` in `nihilo.toml`, or `needs nihilo 2` in a package, and this program knows 1. It may hold words that did not
exist yet, so nothing else of it is read. Take a newer program from where you have this one. The number says nothing about
how new the program is that made the file: it rises only when something would mean another thing than before. Who
lowers it by hand gets an error for each word that is unknown here, and no warning of one that has changed its meaning.

### E010 - Nothing by that name

There is no such package, or it is damaged. `nihilo add` without arguments lists all
packages. A project's own packages live in `packages/`: `use sensor/my-light` finds
`packages/sensor/my-light/package.nhl`. A `package.nhl` right in `packages/` has no name to
be used by. For `nihilo parts`: no part of the registry has a number by that name; the
message lists those that there are. `nihilo explain` takes the whole name of a package, its last word
or the name of a part, in small or large letters, and else names the three nearest.

### E011 - A board is only a plate on the page

The page of a machine draws every board with its parts. For this one no place was found for
them, or its source has a mistake, so a plain plate of its size stands there; everything else
on the page is as usual. `nihilo fab -C DIR`, with the directory of that device, says why.

### E012 - A package changed

After a new version of Nihilo this is usual, and nothing is broken. The device was judged with the packages that `nihilo.lock`
names, each by its version and the hash of its content, and this program brings others. A part may have another limit, footprint
or model now, so what was found before does not hold, and Nihilo takes no other package by itself. One message names them all.

1. `nihilo update --show` lists which are different, and writes nothing.
2. `nihilo update` takes them into `nihilo.lock`. The pins that it chose for the board stay.
3. Judge anew: `check`, `sim`, `redteam`, `fab`. `nihilo diff OLD` with a copy from before says what became different in the device.

To keep the old content, or to order the board once more exactly as it was, install the program of before again: the file says which one
brought each package, as in `from = "nihilo 0.1.0"`, and `NIHILO_VERSION=0.1.0` tells `install.sh` and `install.ps1` to fetch that one.

New prices change no package. Packages of the project itself, below `packages/`, change without a message, for whoever edits them
knows it.

### E013 - The lock file is out of date

Reported with `--locked` only. Run `nihilo check` without it and commit
`nihilo.lock`.

### E020 - This statement does not belong here

The message says what the place accepts. Parts and wires go into `device`, virtual
parts into `harness` inside it, geometry into `board`. A statement that takes no block, such
as `size`, must not have one: nobody would read it.

### E021 - Wrong argument

A value of another kind was expected, such as a voltage instead of a time, or an
argument is missing or one too many. Types of parts and modules start with a capital
letter. A net of 0 V is no supply but ground, and says so: `net GND ground`. In a package
also: a pin whose `vih` is below its `vil`, a circle that is wider than high, the plus of a
`battery` at a pin that is no `power-out`. `nihilo parts`
wants a condition whole and with its unit: `volts>=60V`.

### E022 - Something required is missing

A device without a ground net, or with two that nothing connects and from the second of which
no net counts: wire them, or say `net F24 24V over FGND` if that side stays apart. A file without a
`device`; a model element without a parameter that has no default. In a package also: an
input without a `supply` or thresholds in volts, a footprint with an `opening` but no `body` that it belongs to, plated holes without the length of the
`leads`, a machine-placed part without `cpl`, an `mcu` without its memory or start-up files,
a part without `class`, a `stimulus` without its range or without words that say what it
means, a file that does not begin with `package "1.0.0"`.

A warning: the model of a part calls `nh_tell(p, NH_TEMPERATURE, ..)`, but its package has neither `tells temperature` nor a thermal
resistance, so `safety` refuses a promise about its temperature and `redteam` does not hear of it.

### E023 - A package refers to a file that is missing or malformed

Catalogs are CSV with a header line; models and drivers lie in the package directory, or in
that of a package it uses: `use switch/ts1187a` and `driver "switch/ts1187a/button.c"`.
`behavior` names a model, which defines a `const nh_model`; a driver, which includes `hal.h`, stands
behind `driver`. `nihilo explain` of a package names the model and the drivers of each part.
A catalog needs a line below its header, and every column has to be of use: as a `param`, for a
number of the definition, in `model`, as `PARAM_NAME` in the C file of `behavior`, or to order by, such as `mpn` and `usd`.

### E030 - Unknown type

No package that this file uses defines this part or module. Every file has its own `use`
lines, packages included. The message names the package if there is one; `nihilo explain
Sht40` finds it, too.

### E031 - Wrong parameters

The part or module has no such parameter, or none at all, or needs one that was not given. A family
of parts without parameters needs the number of the product: `Mosfet("AO3400A")`.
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
place on the board, and a function label one meaning: `mcu.adc(cell)` makes the net `CELL`, so another net cannot be called that. `board`, `enclosure` and `limits` say
everything once: with two sizes the second would replace the first without a word. The same
goes for what a part has one of, such as its `class`, `source`, `rating` or `body`.

### E042 - These ends do not fit together

A whole interface meets a single wire, or two interfaces of different kind. Name one
wire, as in `mcu.i2c(bus).sda`. Or an `spi` has neither `miso` nor `mosi` wired: one of them may
stay open and then takes no pin, as with a display that says nothing, but not both.

### E043 - It has no way through

Only parts with two obvious ends, or with a single pin, can be a link of a chain. For
others name the pin or port: `mcu.VDD`, `usb.vbus`.

### E044 - Real and simulated parts got mixed up

Parts of class `harness` exist only in simulation and only inside `harness { .. }`;
real parts only outside. `place` and `text .. near` name parts that are on the board.

### E045 - More parts than a device can have

10000 parts and modules are the most, far more than fit on a board. Modules that hold each
other get there fast: every level that uses the one below twice doubles their number.

### E050 - Two supplies are shorted

The wires connect two nets that were declared with different voltages, or a supply
with ground. The place shown is the wire that brought them together. A `port` with a range, such as `port vin 4.5V..28V`, takes every supply
that stays within it.

With two grounds also: one supply has two names that count from different grounds, such as a net of the device without `over`
and the port of a module on the other side. Write `over FGND` at the net.

### E051 - No two signals to lay side by side

`pair` takes two signals that swing against each other, such as the two data wires of USB. A net
is no pair with itself or with a supply, and it can be in one pair only.

### E052 - No place to take a voltage

`sense u.SN at shunt.B` takes two pins of different parts on the board that are connected: the one
that measures and the one where it measures. A pin takes its voltage at one place only.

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
keep a function where it is, fix its pin (`out: PD2`) and let the other one give way. This is
said once, by the command that writes the new pins into `nihilo.lock`.

### E063 - Two outputs share a timer

They always have the same frequency, that of the latest call. Harmless for lamps, not for
a sounder beside a motor. The chip has no free timer for these pins; free one, or leave it.

### E070 - This scenario makes no sense

It has more than 64 nodes, addresses one that it does not have, looks at a moment after its
end or at an empty window, expects an empty text, counts edges on a net that no input listens
to, waits for darkness `by` some moment (before anything happens everything is dark), or says `once in` a time that is shorter than itself or than
a second.

### E071 - This current is only one of several

`expect current PART` means what a part draws at its supply pin. Of a part with two ends it is all that flows through it,
and of one with more ends and no supply pin what flows through the first element of its `model`. This part is of the last
kind and has another way for a current beside that element, such as a contact that shorts it, and what flows there is not
in the number: the promise may hold while everything goes the other way. Put a part with two ends in series, such as a
resistor of a milliohm, and ask for the current of that.

### E072 - This picture cannot be compared with a display

`expect oled shows "test/busy.png"` wants a PNG with one point for each point of the display, width and height as the display has them, and without
transparent points: nobody could say what is to be seen through them. The message says what is wrong with the file.

Nobody has to draw it: `nihilo sim NAME --frames` writes each picture that a display had below `build/sim`. Look at it, and if it is what you want
take it as the file. Small displays are written enlarged, and where the package of the display says with `screen` how many points it has that is accepted,
too. Where it does not, take the `..-seen.png` which `nihilo sim` writes in just the size of the display when such a promise is broken.

### E080 - Nothing to vary

`vary` needs a part with a catalog and a range that holds at least two stocked
values. It cannot choose among parts whose limits differ from row to row.

### E081 - No variant holds

Each variant the source allows breaks a law, a limit of `require` or a promise of a
scenario, or keeps them only while its parts have exactly their nominal values. The
message names the variant that came closest and what it misses; `data` has the same in
numbers, and how many variants each limit stopped. Widen a `vary`, vary another part,
or let go of a limit. `no variant changes that` names a rating that all of them break by
the same number: no value on the list has anything to do with it, so repair it first.

### E082 - Nobody can measure this

A goal or limit of the `evolve` block has nothing to go by: a part without a price, a
net to which no input listens, a part with neither a supply pin nor an electrical
model, a supply that every scenario changes itself, or something that never happens in
any scenario. Write a scenario in which it does, or ask for something else.

### E083 - No scenario to judge variants by

A cheaper variant is worth nothing if the device does not work with it, and only
scenarios say what that means. Write at least one.

### E084 - A budget of nothing

`--budget` is the number of variants that may be simulated, so it is 1 or more.

### E085 - Not yet with a second ground

The device has a side with a ground of its own (`net FGND ground`, `net F24 24V over FGND`), and this stage knows one ground only. Rather than
pour copper over the gap, or measure against the wrong side, it says so. `check` and `sim` know both.

`sim` in turn measures every voltage against the ground of its net by letting both lie at 0 V. That is right as long as nothing holds one
against the other. A resistor and a capacitor over the gap do not; a source of the harness between the two sides does, and so does a part that
bridges them, such as a resistor from a supply of one side to a signal of the other. Then `expect volts` of a net on the other side is refused,
and the message names the part. `check` finds such a part without a scenario too (C086).

## Additions

### I001 - Added a decoupling capacitor

The datasheet asks for one at this pin. Yours counts instead if it connects the same
two nets, has at least half the value, and is placed `near` that pin.

A value that the assembler does not have on its line costs a feeder, as much as hundreds of capacitors. If another
capacitor of the board in the same case has up to ten times the value, a supply pin gets one more of those; the note says so.

### I002 - Added an I2C pull-up

Sized so that the edges meet the standard with the capacitance of everything on the bus,
without asking more current of a pin than it can sink: at 400 kHz, or at 100 kHz where
that is all the bus allows. The firmware finds the speed as `BOARD_.._HERTZ`.

### I003 - Added a pull resistor

The pin must not float and nothing else held it.

### I004 - Added a level shifter

A driver's voltage is too high or too low for the input it is wired to.

### I005 - Added a test point

The factory needs to touch supplies, the programming pin and the serial port. The leads of a connector
serve as well, but two contacts of a jig stand 2.4 mm apart: of two leads that are closer it touches one,
and the net of the other gets a test point. Say
`test-points none` in `board` to do without, and lose the electrical test, or `test-points top`
to have them on the component side, where a connector covers its own leads.

### I006 - Took finer tracks, gaps and vias

Tracks of 0.2 mm with as much between them only just leave a chip whose pins are 0.4 mm apart, and its
own pads may be closer than that. The program takes tracks and gaps of 0.15 mm with vias of 0.5 mm then,
which the factory makes for the same price. With a `track`, a `clearance` or a `via` in `rules` nothing is
changed: all three are as you say, or as usual.

## Static laws: supply

### C001 - A pin is left open that must not be, or wired that must not be

A part without supply or ground does nothing; some pins must be tied to work at all;
some must stay free because the maker uses them. A ground pin belongs on ground and not on a
supply.
A pin that its package calls `optional` may stay open.

### C002 - A net or part leads nowhere

One pin alone on a net, or a part without wires; a chip with power whose signals are all
left open, an interface of which only a part is wired, or a plug to which the `harness` is wired
and nothing on the board. Harmless on its own, but nearly
always a wire that was forgotten or misspelt.

### C003 - Outside the operating range

The part may work, or not, or only when warm. Feed it from another supply. For a pin that carries a signal it is a level above
what its document allows, from an output, a pull-up or a supply: shift it, or let two resistors share it. As a warning:
the voltage a net is declared with suits the part, but not all of what the regulator
behind it is allowed to make. It is also said of a supply of the harness that gives another voltage, `Adapter(24V)`,
than its net is declared with: every rule believes the net. A level that something outside holds down, such as a divider
at the other end of a cable, is also looked at with the cable unplugged, and the message says so.

### C004 - Beyond the absolute maximum

The part is destroyed or its life is cut short. Nothing in simulation will be
kinder. For a connector or a switch it is the voltage between its contacts, as far
as their nets have one. For a fuse it is that of its supply, which stands across it once it has opened.

A supply is taken to be as high as what makes it may make it. An adjustable regulator makes what its two resistors say,
whatever the net is declared as. Where more than two resistors set it, only the declared voltage is looked at.

### C005 - Unknown supply voltage

The pin hangs on a net without declared voltage, so its limits cannot be checked.
Declare the net: `net V3V3 3.3V`. Said once for each net, with the supply of known voltage that it comes from through
diodes, coils and small resistors.

### C006 - Nothing feeds a net

Something hangs on a supply that has no source: no regulator output, no connector, no
path from another supply. Usually the port of a module was never wired, as in
`buzzer.vcc -- V3V3`. A resistor above 100 ohm is a signal path, unless everything behind it says
with `draws` how little it takes and no more than a tenth of the voltage is lost. In front of a Zener
diode of the voltage of the net it may have any value; in front of a shunt reference such as the TL431, whose divider makes the
voltage of the net within a tenth, any that lets through more than those behind it say they draw. As a warning: something behind the resistor does not say what it draws, and
a milliampere would do no harm.

What carries a supply on: a resistor as above, an inductor, a switch, a transistor whichever way it is
driven, a diode forwards, a Zener diode backwards whose voltage lies between the two nets, and a
regulator that is fed itself. The diode that protects a regulator from its own output feeds nothing.

An output of a chip feeds a net alone, so that firmware can switch a small part off, if everything there says with `draws` what it
takes, the sum is no more than the `max` of the pin, and the resistance of the pin (`drive`) takes no more than a tenth of the voltage.
Put a resistor of some 150 ohm between them, which counts as well: a capacitor of 100 nF straight at the pin takes more than it may
give while it is charged (S003).

## Static laws: signals

### C007 - Two outputs on one net

Whenever they disagree they short each other. Use open-drain outputs with a pull-up,
or a buffer that can be switched off.

Chips that share the answering wire of an `spi` take turns as long as each has a chip select of its own. With one net for two of them, or
with one on ground, both answer at once. Any other output takes turns where its package says which pin makes it let go,
`off-while OE high`: two of them that one line switches on at different levels never meet, and with a line for each it is up to the firmware.

### C008 - An output is shorted

A push-pull output is wired straight to a supply or to ground. One that is all that feeds the supply is judged by C006.

### C009 - A level that the input may not read

The highest voltage this net can reach is below what the input is guaranteed to read
as high. It may work on the bench and fail in the field. Power both sides from the
same supply, or let inference add a level shifter by wiring them directly. Or what pulls
the net low does so through a resistor that is too large next to the pull-up.

An output is taken to stay 0.1 V below its supply while everything on the wire says that it takes
next to nothing, by its resistance where a current is known, and 0.4 V below where nobody knows it.

### C010 - Overvoltage at an input

The net can rise above what the pin survives. A divider or a level shifter helps; a
series resistor alone limits the current but not the voltage.

### C011 - A floating input

No output, no pull resistor and no wire defines its level. It will pick up noise and
may draw extra current. An input that is not needed goes to a supply or to ground, or to what
its own chip has for that: an analog pin of the same part counts as a level.

### C012 - Two targets answer to one I2C address

Change the address if a part offers that, use another bus, or another part. The same is said of two servos on one wire that have
the same `id`: `Sts3215(id: 2)`.

A warning tells of a chip that answers to a second address as well from the moment it gets power, as one for all of its kind (`also` in its
package): what is meant for the chip that has this address for its own reaches both, until firmware ends it. `nihilo sim` does the same.

### C013 - Pull-ups are missing or wrong

Without pull-ups an I2C bus never goes high. Too large ones make the edges too slow,
too small ones overload the pins. `data` holds the permitted window. Modules often
bring their own pull-ups; several in parallel may be too strong. Fitting ones are added
to a bus, `mcu.i2c(bus) -- env.i2c`, but not where pins are wired one by one.

Capacitors that are drawn at a wire count: 4.7 kohm and 330 pF rise in 1.3 us, and even at 100 kHz only 1 us is allowed. Where pins
are wired one by one the clock is not known, and 100 kHz is what is asked for.

The same code warns of other wires that nobody holds. On a `half`, where both sides send in
turns, the wire floats between two messages, and what it catches is read as characters. And chips
that share an `spi` answer both at once while the firmware does not hold their select lines, which is
at power-up, in reset and in sleep. A resistor of 10 kohm to the supply answers both. One chip alone on
its `spi` needs none. A note tells of a serial output that leads into a level shifter: until the firmware runs it floats too, and the shifter
hands on what it catches. Some controllers pull that pin up by themselves after a reset.

### C014 - The two wires of an I2C bus are swapped

One wire connects the data line of one part with the clock of another. Neither hears the
other. Whole interfaces cannot be mixed up: `mcu.i2c(bus) -- env.i2c`.

### C015 - Not the capacitor that the datasheet asks for

The capacitor at a supply pin holds the voltage while the chip draws its current in
bursts, and keeps a regulator from swinging. Another `value`, or a search, gave it less
than half of what the datasheet of the chip names. The simulated chip may run all the same,
the real one resets now and then.

The capacitor of a bootstrap or a charge pump lies between two pins. With its other end on ground
it holds nothing up and is charged anew at every edge. With both pins on one net, or joined by a resistor of up to 1 ohm, there is no
capacitor at all, whatever stands in the list of parts: the upper transistor never switches on, the pump makes no voltage. The
compiler adds none there.

The datasheet may also name a largest value, which holds for everything between the two pins
together, and a range for the series resistance. Outside of them a regulator swings, or a charge
pump does not get to its voltage in time.

Some capacitors go from pin to pin: the one that feeds the driver of the upper transistor lies
between its pin and the switching output. Taken to ground, it is charged and emptied through the
chip with every pulse, and the upper transistor stays without a drive.

### C016 - Two sources feed one supply

Two regulators, or two USB sockets, deliver into one net. The stronger one drives its
current into the other: two computers feed each other through their cables. Join them
through diodes or a switch, or use only one. A diode protects the one behind it alone: a battery that
comes in through a diode still feeds the computer behind a USB socket, or the converter, that lies on the net
without one. A cell beside its charger does not count, two cells beside each other do, and neither is a chip that joins two by itself. A regulator inside a chip whose output is wired
to the supply of the same chip feeds nobody. A fuse or an electronic fuse makes no supply of its own: what counts is the source
before it.

### C017 - A text names another net

`text "GND" near j.P1` stands beside a contact that carries 5 V, or a text says `5V` and the
contact is ground or on 12 V. Whoever wires by the text destroys the device. Compared are words
for ground (`GND`, `VSS`, `0V`), for the two ends of a supply (`+`, `-`, `V+`, `BAT-`, `VIN`,
`VCC`, `VDD`, `VBUS` and the like) and voltages (`5V`, `3V3`, `-12V`), these within a fifth.
Other names are not looked at, and neither is a text placed with `at`, nor one near a whole part.

### C018 - The wrong way round

An electrolytic capacitor or a cell lies the wrong way round between two nets whose voltages are
known. Turned round it heats up, and may burst. The package says so with `need polarity PLUS MINUS`,
and how much it bears: `need polarity PLUS MINUS 1V`. Nets without a voltage of their own, such as the middle of
a divider, are not judged.

### C019 - A pin on another net than its maker wants

Pins for the maker's tests and pins that have to lie on ground, whatever the device is for:
`need tie TEST GND` in the package. Straight or through a resistor to that net is right, anywhere
else, and open, is not.

## Static laws: load

### C020 - Too much for a diode or LED

The current through it exceeds its rating, or a clamp conducts permanently: it breaks down
at this voltage, or stands the wrong way round. A surge clamp may not be on a net above the voltage
up to which it does nothing. What the battery or the source at the plug gives at most counts, four full
lithium cells are 16.8 V, but between that voltage and its breakdown, a tenth above it, only what the net itself says. Choose a larger series resistor or another
diode. A Zener may conduct as long as the voltage of its net drives no more through it than its
rating allows.

### C021 - Too much for a pin

What hangs on this pin, alone or all of it together, needs more current than it may deliver.
Switch the load with a transistor.

### C022 - Too much for a resistor or a fuse

It would run hotter than its rating allows: take a larger resistance or package. Or it carries
more current than it is made for. A fuse belongs in series with what it protects. As a
warning: a resistor in series with a switch or a transistor gets too hot if that stays on;
short pulses may be fine. Two transistors in the same path, as in a half bridge, are not taken to be on at
once: write how much the net of a shunt carries, `net SH amps 10A`, and that is what it is judged by.
Where a resistor on such a net would take more than half of the highest supply for itself, the word is taken to be
about another branch, and one in front of capacitors and inputs carries nothing to speak of. Or the fuse at the entry of the supply is smaller than
`limits { supply-current .. }`, so it could blow while the device keeps its promise. Resistors side by side share the current by their
values, and behind an N-channel transistor whose source is its output a resistor gets no more than the gate has above the
threshold.

### C023 - Too much voltage for a capacitor

Ceramics should see at most half of their rated voltage or they lose most of their
capacitance; above the rating they fail short. Ask for more: `Cap(10uF, volts: 25V)`.

### C024 - The regulator cannot do this

Its input is too low for the output, or its output does not match the declared net. Where the input is a supply that varies, `net CELL 3V..4.2V`,
and high enough at its upper end, a warning names the voltage below which the output goes down with it. Where a
cell hangs on that net, as `net BAT 3.7V`, a charger may go up to the voltage of the full cell. A
warning means that it could not carry what hangs on its output: what the supply pins there `draws`, the
resistors, or what the net is said to carry (`net V3V3 3.3V amps 200mA`), and never more than
`limits { supply-current .. }`. Where a part does not say what it draws it is a note that names the part. If the device has only
one regulator, and nothing that moves or heats, the note counts all of the supply current; otherwise nobody knows how that is
shared, and one line for the whole device names the regulators that were not looked at. The parts that take most are named
with what was counted for them, always the most that each may take. What really flows, only `nihilo sim` can tell. Once every scenario has passed there, the
warning is gone. Of a charger with a cell on its output nothing is asked: the cell gives the rest.

The same is told of a load switch whose limit a resistor sets. What is compared is the lowest limit that a piece of
this part may have, and all that the parts behind it `draws` at one moment. Twelve lamps that show a faint white take
56 mA in the mean and 432 mA for some microseconds, many times a second.

### C025 - The regulator may get too hot

The heat is (input - output) x current, here with the current that C024 describes.
Lower one of them, or take a package with a better path into the board. The estimate uses
the thermal resistance of the datasheet; `nihilo sim` knows the real current and `nihilo
fab` the real board. `view` and `fab` tell with P001 where the chip really gets too warm, and
leave out this estimate.

### C026 - A light that never lights

Whatever the outputs do, its cathode is no lower than its anode. Current enters a chain on
the left: `V3V3 -- r: Res(1k) -- led: Led(green) -- GND`.

### C027 - A transistor that does not switch

Something drives its gate, but it cannot be off, or not fully on:

- The source of a P-channel transistor lies too far above the highest level of its gate. An
  output of 3.3 V cannot switch off a supply of 5 V: a resistor to the source has to lift
  the gate, and an N-channel transistor pulls it down.
- Drain and source are swapped, so that the body diode conducts.
- An N-channel transistor lies between a supply and its load. The source follows the gate
  and stays the threshold below it. It belongs between the load and ground.

### C028 - A button that shorts a supply

Pressed, it connects two supplies, or a supply with ground. A button pulls an input of the
microcontroller to ground, which reads high otherwise: `mcu.in(button) -- sw: Button -- GND`.
What it switches stands in series with it.

### C029 - A gate that floats until the firmware runs

The pins of a microcontroller let go at power-up and while it is programmed. A gate that
nothing else holds keeps whatever charge it gets, and motors, heaters or valves twitch or
stay on. A resistor to the source decides: `q.G -- r: Res(100k) -- GND`.

The same holds for an input whose package says at which level the part keeps still (`rests low`, `rests high`): with DE of an
RS-485 driver open nobody else on the bus can speak while this controller is in reset, and with the enable of a motor driver
open the motor may move. A resistor to the other rail holds it on, which is worse.

## Static laws: board and enclosure

### C030 - The outline cannot be made

Too small, larger than 470 x 500 mm, corners rounder than the board; a hole that breaks
through the edge or leaves less beside it than `edge` in `rules`, or than 0.3 mm; two holes
that run into each other or leave less between them than `hole-to-hole`; heat sinks whose area goes
beyond the board or overlaps another one.

An `outline` names its corners in the order in which one passes them, crosses itself nowhere, and
has round corners only where they fit between their neighbours. The factory mills around it with a
cutter of 1 mm: corners that point inwards need a radius of 0.5 mm, and a notch that width.

A cut-out is milled with a cutter of 1 mm: it is as wide at least, and its corners have a radius of
0.5 mm or more. Beside it, to the edge, to a hole and to the next cut-out, as much of the board has
to stay as beside a hole.

### C031 - The board is too full

Above three quarters routing gets hard, above one the parts do not fit. Enlarge
`size`, or put parts on the solder side with `place .. bottom`.

### C032 - The device exceeds the limit on its size

`limits { size .. }` is the outer size. Walls and gaps count; so do the tallest part and
what stands out of the lid, such as the plunger of a button or the shaft for a knob, and out of a wall, such as an antenna. Without an enclosure it is the
size of the board with everything that stands on it or reaches over its edges. The device is not turned to make it fit: the
message says when swapping width and depth would do. `check` knows what the source says, also of an `assembly` around the device; once the parts have
their places, `fab`, `fab --draft` and `view` measure again, and if there is an `assembly` with the device in it, the last such one with all that it
puts together. The message names what reaches out farthest at both ends.

### C033 - A connector is not at an edge

Its plug could not get in. Place it: `place usb.j edge bottom`.

### C034 - Something reaches deeper than the enclosure

The leads of a through-hole part, or a part on the solder side, need more room than `below`
gives in `enclosure`, 0.2 mm of air included. Leads count from the surface the part stands
on, less the thickness of the board.

### C035 - Two fixed parts are in each other's way

Or one stands on a screw, or does not fit inside the edge. A part needs its courtyard on its
own side and room around its plated holes on both: of two that stand on two sides of the board the help names the holes that come out below the other. Bodies may overlap where 0.3 mm of air
remains between them, as under a display on a pin header, unless the lower one needs an
opening in the lid; beside each other they need 0.3 mm as well, because parts are not made more
exactly. In an enclosure the plugs of two sockets, grips included, need room side by side, and
no body may stand where one of them passes the edge. The pads of a socket at the edge may not
keep the `edge` of `rules`; then no place helps, but a smaller `edge` does. A socket that the source puts where it does not reach
through an edge of the board takes no plug, whatever stands before it: `edge` and the side put it there. A rounded corner takes room that the size of the
board still counts; the message then names the largest `corner` with which the part fits. It also gives
the room of each part in board coordinates, and `data` does too, with the screws as
`[x, y, diameter]`.

### C036 - Nothing holds the enclosure together

The screws go through the floor and the board into the lid, so the board needs at least two
holes.

### C037 - Finer than a factory can make it

A value in `rules` is below what the reference factory promises. Thick copper is etched
less finely, and a hole is at least a tenth as wide as the board is thick. The tables are
in [FAB.md](FAB.md).

Or the pads and holes of a footprint are closer to each other than `rules` or the copper
allow. No layout can change that: ask for less, take thinner copper, or another part.

Or a pad, its hole or the ring around it is narrower than the factory makes them. A pad has
0.2 mm at least and as much copper as one of 0.25 mm x 0.25 mm: make it wider or longer in the
package, and say there why it differs from the datasheet. Round lands for balls may have 0.2 mm, but below 0.25 mm the board has to have `finish enig`.

### C038 - A text that cannot be printed

It reaches beyond the edge of the board, or so close to it that it would be cut.

Or the font lacks one of its signs. It has the letters, digits and signs of ASCII, and
`µ Ω ° ±`; anything else would be an empty box on every board. Chinese characters are not
among them: write such a name in Latin letters.

### C039 - A part of unknown height

The enclosure is as high as its tallest part needs. A part whose package has no `body`
counts as flat, so the lid may not close over it. Take width, depth and height from the
datasheet: `body 3mm x 3mm x 0.9mm`.

### C075 - A body that its leads do not reach

`body W x D x H at X Y ABOVE` puts the body so far above the board that leads going straight up from
their holes pass beside it. Mostly the package was drawn wrong: a width instead of a length, or a height
that belongs to something else. Compare it with the datasheet. Where the leads really are bent towards the
body, as those of a band around a battery, this note changes nothing; the picture shows them bent. Nothing
is said of a body that lies no higher than its leads are beside it, like a resistor held off the board.

### C076 - A magnet that its chip does not feel

A chip that tells the angle of a shaft needs a magnet that gives a field between two numbers of its datasheet: too weak, and the
angle is noise; too strong, and it bends. `magnet 6mm x 2.5mm N35 over enc gap 0.5mm..2mm` in `board` says which one there is and how
far away; `outside` behind it adds the lid and the air below. The field is computed where the datasheet measures it, for the
weakest piece of its grade, farthest away and at the highest `ambient`, and for the strongest, nearest and coldest. The hint says
from where to where this magnet does. Left out: iron nearby, which bends the field, a magnet beside the axis, and one that has been so hot
that it lost some for good (N35 from 80 °C). As a note, it says that nobody has named a magnet.

### C077 - What lies over the board has no room

A `body` in `board` says what lies over the board and is soldered to nothing. It lies over a hole whose screw has a head higher than the
gap (counted as high as its thread is wide, as ISO 4762 has it; other heads are lower), over one where the enclosure is screwed together,
in another `body`, or in a wall. The message says in which, the hint how far to move it. Parts in its way are told of by C035, or by F020
in a finished layout.

### C060 - Nobody presses such a board

Boards of four and six layers are made of sheets that the factory has, and `thickness`,
`copper`, `finish` and `stackup` have to fit to `layers`. They are 1.6 mm thick here, because
only of those it is published how far the layers are apart; `copper` is 35 or 70 um; six
layers get `finish enig` and no tin; the name of a `stackup` says for how many layers it is.

### C061 - A crystal with the wrong load

A crystal swings at the frequency on its case only with the capacitance that its datasheet names between
its ends. The capacitors from each end to ground are in series for it: two of 20 pF are 10 pF, not
20. Tracks and pins add 2 pF to 7 pF, an estimate. With too little it runs fast, with too much slow, and with far too
much it does not start. Two of `2 x (load - 4.5 pF)` are right. A chip that brings these capacitors
itself is not known to the check.

### C062 - A large current without a name

Two transistors for 5 A or more, a shunt of 10 mohm or less, or a contact for 10 A or more lie on one net, and
the source names neither a current nor a voltage for it. So it is laid as thin as any signal. Say what it
carries: `net SOURCES amps 20A`, or `net SOURCES 12V` where the voltage is always the same. A net
with one such end only is not judged, and neither are bridges inside of a chip.

### C063 - Nothing melts

A plug with contacts for 5 A or more is fed from the `harness`, or a battery is on the board, and a transistor, a
regulator or an electrolytic capacitor hangs right on it. When that fails, it fails shorted,
and gets all that the supply has. Put a fuse behind the plug. Where the supply itself gives less than 5 A, say
so with `rating { amps 3A }` of its part, as a cell with a protection of its own does. USB is not
judged: its sources limit themselves.
What is not seen: a fuse in the cable, and a short behind an inductor or a resistor.

### C064 - Nothing holds the board

Two or more connectors for cables sit at the edge of a board without a hole and without an enclosure.
Whoever pulls at one cable pulls at the other. Write `screws "M3" inset 4mm` in `board`. A note, since
some boards are glued or clamped.

### C065 - A chip and its crystal do not know each other

A parameter such as `hse: 8MHz` tells the microcontroller, and the program on it, that a crystal of this frequency is
between two of its pins. An error where there is none, for the program waits for it for ever, and
where the one that is there has another frequency, for then every baud rate and every delay is wrong. A
warning where there is a crystal and the parameter is missing: the chip runs from its own clock, which is less
exact, and other functions may get the two pins. A resistor between chip and crystal does not matter.

### C066 - The device may be too heavy

`limits { mass 80g }` holds for board, parts, case and what the last `assembly` with the device in it puts around it, or without
one for all solids. `fab`, `fab --draft` and `view` weigh it once the parts have their places. Prints count as full. Few
datasheets tell the mass of a part, so there are two numbers: one with what is known for sure, and one in which every other part is
as heavy as its body filled with 6 g/cm3 (an estimate that no part should reach), every layer all copper, and the screws of the case
count. An error if the first is above the limit, a warning if only the second is, or if something has neither mass nor size.

### C067 - A USB inlet that some sources do not feed

A device with a USB-C socket is found by 5.1 kohm from each of the two contacts CC1 and CC2 to ground, two resistors.
Without them a source that has a USB-C socket itself gives nothing, and only an old charger with the flat socket works.
With one resistor for both, a cable with a chip in it adds its own, and the source sees no device: so it was with
the first Raspberry Pi 4. A chip on these contacts, one that asks for 9 V for example, brings its own.
And who is plugged in may take the charge of 10 uF at 5 V: a computer switches a socket off that is shorted for longer.
The capacitors on the inlet and behind fuses, inductors, diodes and resistors up to 1 ohm are added up, ceramic ones with what they have left
at 5 V. Put more behind a load switch or a regulator that starts slowly.

### C068 - A plug that does not go into its socket

A part that is delivered with the device says with `plug "PHR-2"` which housing its leads end in, and the connector
that carries all of its nets takes another one. Housings of 2.0 mm and 2.5 mm look alike on a drawing. Both words come
from the packages and are compared letter by letter, so two makers' numbers for one shape are told as well. Where
either says nothing, nothing is judged.

### C082 - A plug whose contacts lie in another order than those of its socket

The housing fits and the nets are the right ones, but at other contacts: a bus servo then sends the current of its motor through
the signal wire of the controller. Makers count from either end, so the package of the part says which pin lies at which contact of the
socket, `plug "5264-3P" SIGNAL VCC GND`, from pad 1 on, and that is compared with every socket on the board that takes the plug and
carries all of its nets, also through a cable of the bench with less than 1 ohm. An error. Where sellers do not agree, as with
the plugs of lithium cells, the package says `varies` and why, and the check only reminds you to measure before you connect it.
A part whose package names no contacts is not judged.

### C083 - The case stands in the picture of a camera

A lens sees the more to each side the further it lies behind the outside of the lid: half the view across is the distance times the tangent
of half its angle. If the window of its part is narrower there, the picture has dark edges; without a window it is dark. The help says how
large the window has to be. A camera that does not look out of the lid sees the inside of a wall, for cases have windows in the
lid only. A warning. Reckoned as by a pinhole: a wide lens that bends what it shows may see a little more.

### C084 - Nobody says what a picture shows

A camera gives pictures of several sizes. One whose sides are in another proportion than those of the whole picture leaves something out,
and where its document does not say what, a program that measures angles in it goes wrong. A note. That a mode of the same
shape shows the whole picture is not known either, but nothing tells it.

### C085 - What stands in a line is not what the chip wants there

The outputs of USB at 12 Mbit/s have 28 to 44 ohm (USB 2.0, 7.1.1.1). Some chips have all of it inside, and their makers forbid a resistor in the line;
others have a part of it and ask for the rest, 27 ohm for instance, close to the chip. Both look the same on a drawing, and a resistor
copied from one to the other makes the edges too low or too steep. Counted is the way from the pin to the plug, or to the
next chip that speaks the same: resistors, beads and coils. A guard against sparks, a choke for both wires of the pair and the switch of a chip count
as nothing, and so does a bridge of 0 ohm. The package says what its maker wants (`need series`); where it says nothing, nothing is found.

### C086 - Something reaches over the gap

The device has a side with a ground of its own, and a part joins it with another one: a resistor from a supply here to a signal
there, a chip with a pin on the wrong side, a bridge between the grounds. Then the sides are not apart, and the first long cable
or fault of the mains finds the way. What is made for the gap may cross it: isolators, optocouplers, relays, converters with two windings. It is known by
the package, in whose `model` nothing leads from one side to the other. A resistor of 1 Mohm and more and a capacitor may cross
as well; whether they bear the voltage between the sides, and whether copper and creepage are wide enough, nobody checks yet.

If a name is on the wrong side, say `over FGND` behind the net. If the sides may be joined, the device has one ground: declare one.

### C069 - Measured against itself

The converter of most controllers says how many parts of its own supply a voltage is. A divider from that supply therefore
gives one number for ever, and a battery behind a linear regulator is seen only as long as the regulator has something to
spare: below that both sink together and the number stands still, so firmware that waits for a lower one waits in vain.
The first is a warning. The second is a note with the voltage at which it begins, for supplies below 1.5 times what the
regulator makes; for higher ones it does not matter. Reported where the package says what the converter
compares with (`function adc in against VDDA`), and for dividers of two plain resistors.

### C040 - Discontinued, or about to be

The maker no longer recommends or makes the part. Do not start a design with it.

### C041 - No part number or no price

The part cannot be ordered, or the cost limit cannot be proven. Complete `source` in
its package. A part of class `test-point` that has neither number nor price is bare copper,
which nobody buys. With one of them it is bought and paid for like all others.

### C042 - Not made for these temperatures

The ambient range in `limits` exceeds what the part is rated for.

As a warning it is about a part that the compiler has added, a capacitor beside a supply pin: the board is
warmer than the air around the device, 25 K are reckoned with, and it bears less than that. Where the
catalog has one that bears it, that one is taken, for parts of your own as well unless you name the number.

### C043 - The parts cost too much

The bill of materials alone is above `limits { cost .. }`, at the prices for the
quantity given there. `nihilo evolve` with `minimize cost` finds cheaper values;
usually a different part is needed.

### C044 - Advice that nobody reads

`fitting` in the `source` of a part says what a person has to mind who solders it, and stands in the
order sheet beside the parts that are soldered by hand. The assembly line solders whatever has an `lcsc`
number and a `cpl` angle, and reads nothing. `by-hand` takes the part away from it.

### C045 - Nothing says which way round

The pads of the part look the same when it is turned, and its pins do not: one soldered the wrong way
round fits perfectly. `pin1 -2.5mm 1.9mm` in its `footprint` prints a dot there, and the order sheet
names the pin beside it. A part that fits one way only, or whose pads are all the same to the circuit,
gets no word.

### C046 - Two sides want to be the last in the oven

A board with parts on both sides goes through the oven once for each. `handling once` in the `source` of a part says that it
bears that a single time, `handling last` that its maker wants it in the last pass, for what the solder gives off settles in it. Only one
side can be the last: place such parts on the same one. It is an error where one of them would go through twice that bears it once, and a warning
otherwise. The order sheet says which side has to be the last.

### C070 - The cell is charged where it must not be

A lithium cell may be used in the cold and not charged there: below 0 °C metal grows in it, for most makers, and
nothing shows that until it fails. Its package says where it may be charged, `rating { charge-ambient 0C..45C }`, and
`limits { ambient .. }` lets the device be colder or warmer than that. Most chargers have an input for a thermistor that
lies on the cell. Where a fixed resistor or ground stands in its place the charger goes on however cold it is, and some
have no such input. Lay the thermistor there, or let the firmware switch the charger off, or narrow `ambient`. What the firmware does
is not seen here, so the warning stays then, and no scenario says by itself that a cell is charged in the cold.

### C071 - The ends of a CAN bus

The wires of a CAN bus need 120 ohm between them at both ends of the line. Without any they hardly get back to rest after a bit,
and what works with 20 cm on the table fails in the machine. A third one takes so much from the level that a driver need not reach
it: it is made for 45 ohm and more. Everything between the two wires counts, resistors in a row and split ones too, and those of
the harness; one behind a switch may be there or not. If the bus leaves the board through a connector and nobody ends it, that is only
a note, for the ends may be elsewhere. Between the units of a machine J031 says it.

### C072 - A warm diode against a resistor

A Schottky diode lets a few microamperes through backwards at 25 °C, and a hundred times as much at 100 °C. Beside a pull-up of
100 kohm that is a level lost, or a time limit made of a resistor and a capacitor that ends too soon. Reckoned with is the typical
curve of the datasheet (`leaks` in the package) at 25 K above the highest ambient, which is an estimate of how warm it is inside,
and named from a tenth of the voltage on. A single piece may leak ten times as much: the tables of the makers allow it.
The simulation does not play it: backwards its diodes carry the saturation current of their forward curve, whatever stands
in `leaks`.

### C073 - A gate too far from its source

Between the gate and the source of a field-effect transistor lies a skin of oxide that bears 8, 12 or 20 V, whichever way round,
and is broken for good by more. A P-channel transistor in a supply of 15 V whose gate another one pulls to ground gets all of the 15 V.
The rule takes the source where it stands at a known voltage, and the levels that the gate can reach: with its resistors alone,
and with each transistor, switch and pin around it on by itself. Resistors share the voltage, and a diode between the gate and a
known voltage holds it: a Zener diode at its breakdown. `gate` in the package is what it bears. Not looked at are gates that a chip
holds with a pin whose level no package tells, sources that move, and spikes; the simulation measures the voltage in all of them (S003).

### C074 - The diode of a converter

Many converters switch only one half themselves. In the other the current of the coil goes on through a diode outside. Without it
the coil drives the pin tens of volts below ground, or above the output, and the chip breaks at the first period. The rule looks
for a diode between the nets that the package names with `need diode`, straight or behind a shunt of up to 1 ohm; the one inside
of a transistor counts. It says when there is none, when it stands the wrong way round, when it blocks less than it gets in
every period (the input of a step-down converter, the output of a step-up one), and warns when the average current is more than
it is made for: at a step-down converter what the output takes, `amps` of its net or the sum of what the parts say, times the share of
the period in which the switch is open. Not looked at here are the peak of the current, the heat, and the spike that comes with a
long way: `nihilo sim --exact` computes the first two.

### C078 - A spark goes into a chip

Whoever plugs a cable in may carry some kilovolts. From this contact they get to a pin of a chip, straight or through resistors and
coils, and no part on the way is made to take them: at 8 kV behind 330 ohm that is 24 A, and what a pin bears by `esd-hbm` is little more
than one, 2 kV across 1500 ohm. The rule counts as protection a part with `esd-contact`, `esd-bus` or `standoff` in its ratings, a diode to ground or to a supply, a capacitor of
100 nF or more to ground or to a supply, and a series resistor so large that less than the pin's own limit gets through. It looks at the contacts of
`class connector` that carry a signal, and says one line for each connector; it is a note, for nobody but you knows whether a hand gets
there. `nihilo redteam first` strikes them all and computes what arrives (R002). Before the first layout is the time to look:
a clamp has to sit right at the connector.

### C079 - An output with too little or too much on it

The current that an adjustable regulator takes for itself leaves through its output. When all that hangs there takes less, the voltage climbs,
towards that of the input: `need least-load VOUT 10mA` in its package. Only resistors to ground count, the divider among them, as nobody knows
that anything else always draws. It is a warning where nothing else is on the net, or only a plug that somebody may pull out, and a note
where other parts are. `nihilo sim` shows the climb for a typical piece.

An amplifier whose output holds a capacitor directly rings, or never comes to rest: `need most-load OUT 100pF by INN`. The number holds for a
follower; with resistors at the inverting input it is multiplied by the gain that they set. The simulation does not show it. Put a resistor
between the output and the capacitor, and take the feedback from the output itself.

### C080 - A breaker that cuts a cable nobody simulates

An electronic breaker or load switch opens within a microsecond, and the current in the cable behind it does not end so fast: with
0.5 uH, half a metre of two wires, the output of the switch goes 0.8 to 2 V below ground for some microseconds, and with more cable or a
faster cut farther. Many such chips allow 0.3 V there. The wires of `harness` have no inductance, so no scenario and no attack shows it,
until `world/cable` stands there: `TwoWires(1m)`, whose far end a scenario shorts with `shorted`. Then S003 tells what is too much. What
helps is a Schottky diode from ground to the output, large enough for the whole current, close to the switch (F033). The note comes where
such a switch leads to a connector, straight or through a fuse, a coil or a transistor, and nothing with an inductance hangs there; not
where the output bears as much below ground as the supply is above it.

## Static laws: purchase

### C050 - Firmware and microcontroller do not match

A microcontroller without firmware, or firmware without a microcontroller. An empty
microcontroller is a warning until `nihilo fab` is to make a package of it, which it refuses.

With several controllers `firmware` below `[device]` does not say whose it is: give each its
own `sources` below `[firmware.<path of the part>]` in `nihilo.toml`. The path must be that of a
microcontroller, and nobody gets firmware from both places.

`memory = "ram"` in `nihilo.toml` is for a chip whose package has a `ram-script`. For the others take the line out.

## Static laws: machines

### J001 - A cable that does not fit its ends

A cable ends at a part that is no connector, two cables are plugged into the same one, or a wire
comes to a contact that the board leaves open. Give the board a connector for each cable; what
passes a supply on needs two. Contacts with screws may hold two wires, of cables that lead on to the next board: `twin 0.5mm2` in the `rating` of the
connector says how thick each may be then. Or a wire is thinner or thicker than what the contacts hold: `section` of the cable
against `wires` in the `rating` of the connector. Without `wires` in its package nobody compares them.

Wires may be soldered instead, into the holes of a part of class `test-point` whose pads all have a `drill`. There several cables may share a part, but each hole takes one wire,
unless `twin` in its `rating` says two. A wire whose copper, taken as one round wire, is wider than the hole is an error. If only a strand
of that copper is wider, it is a warning: layers of equal wires around one are up to 2/sqrt(3) = 1.155 times as wide as one round wire of the same copper, so 1.3 mm2 need 1.49 mm and not 1.29 mm.
Tin on the strand, and the room that solder needs beside it, nobody adds; of two wires in one hole each is looked at alone.
A part that a cable is said to end at, and none of its wires does, is a warning.

### J002 - A missing or wrong ground

A wire joins the ground of one board with something else on the other: compare the contacts of
both connectors, one of them is probably turned round. Or a cable brings a supply and no ground,
so that the current cannot come back. Two boards that only talk to each other get a warning when
no cable joins their grounds. A net behind a fuse, a bead or a resistor of together no more than 30 ohm at ground
counts as ground, for that is how a thin wire is kept from carrying the current of a thick one; one behind a capacitor or a diode does not.
One behind a resistor of up to 1 kohm that nothing but plugs and capacitors touches is no mistake either, but it
is no common ground: the boards need another wire for that.

### J003 - Two voltages on one wire

The boards at the ends of a cable state voltages for this net that are more than 10 % apart.

### J004 - Nothing feeds this, or several do

No unit delivers power to nets that cables join, usually because `without` took the bench supply
away: the machine needs a unit with the battery, or one that keeps its supply. If several units feed
the same net, most often the bench supply of a device is still there; currents and losses are then
worked out as if the first of them were alone. `fed pump/V24` in a machine that is a part of a
larger one says that it gets this supply from there; in the larger one it counts no more, and something has to feed it.

A board may pass on what it gets by cable, through a switch, a fuse, a shunt or a regulator. If such
boards feed each other in a ring, there is no source at all.

### J005 - Nobody says what a unit draws

Without `limits { supply-current .. }` in the device nobody can tell whether the cables bear its
current. The simulation of the device holds it to that number.

### J006 - A cable or connector for too much current

Added up are the `supply-current` limits of all units behind the cable, as if all took it at once, on
the shortest way from the source. The voltage lost is that of copper at 20 °C, there and back,
summed over all cables on the way; tracks and contacts are not in it. `limits { cable-drop .. }`
says what is allowed, 5 % if nothing is said. A machine inside another one that says it is held to it besides, from where
the supply comes into it to each of its units. A contact may carry what `max` in the package of the
connector says, and several contacts share their current evenly.

### J007 - The world of a test is still there

A part of the `harness` of a device is on a net where a cable comes to. It stood for what is now at
the other end: `without term` in the unit takes it away. Or it is on the shaft of a motor that moves a joint now,
such as the load of a test bench. What has to be there in the machine as well stays without this question after `with term`. A bench supply may stay where the machine
is fed from outside; J004 tells when there are two.

### J008 - A source, fuse or switch for too much current

All units that hang on a board may draw the `supply-current` of their devices at once, for instance when
several joints are blocked. That current flows through every part between the source, or the plug that it
comes in by, and the plugs that it goes out by, and one of them bears less by the `rating { amps .. }` or
the `max` of the pin in its package. Parts side by side share evenly. A regulator that changes the
voltage takes the same power and a quarter more. What the board itself draws is not in it.

Where a cell is on the net, also in the `harness` behind a lead, a fuse or a switch, the current comes from the cell, and not from the chip that charges it there.
A switch inside such a lead counts as it stands at the beginning.

A unit that hangs on a supply with nothing but resistors above 100 ohm, capacitors and inputs takes the voltage over these resistors, and not its `supply-current`, if it has a source of its own or
another cable brings it one: a wire that only tells one board that the other is on feeds nobody. With only a plug or a hole on that net, or anything else, the whole `supply-current` counts.

### J010 - A unit without mass

It moves with its link, and nobody says what it weighs. Without `mass` it counts as nothing.

### J011 - A drive without limits

Say with `speed` and `torque` (or `force`) what the joint may never exceed.

### J037 - A joint that a cable does not know of

The two boards sit on links that a joint moves against each other, and the cable has no `over` for it. A cable that is bent
a million times is another one than a cable that lies still, and only with `over` it is told when a joint would wind it up (J012).

### J038 - A cable that is too short for a slide

A slide moves the ends of the cable along each other. Wherever the boards stand, at one end of the travel the ends are at least half
of it apart, and the cable is shorter than that. That a longer one reaches is not said: the way that it takes nobody has told.

### J039 - An emergency stop that nothing is said of

A part whose package calls it a stop (`param stops`) is on the board, and neither `safety { when set BUTTON.pressed 1 { .. } }` of the device nor
a `stop` of the machine says what is dead once it is pressed. So no program tries this button, and a wrong wire at it stays unseen. The hint
has the lines to write. Other buttons get no such note: whether they stop something nobody can tell from their package.

### J012 - A cable over a joint that turns without end

It would wind up and tear.

### J013 - The machine is too heavy

All links and the units mounted on them together, against `limits { mass .. }`.

### J014 - A drive that cannot hold the arm

What hangs on the joint pulls harder than the `torque` or `force` of the joint in at least one pose
within all ranges; the hint names one. Counted are the links and the units with their mass, without
the help of friction and without anything that the machine carries: a load comes on top. Poses in
which links would touch count too.

### J015 - A drive that nothing turns

`drive` takes the pin of a `port` of the kind `SHAFT`, such as that of a motor. A contact, or the
signal of a servo, turns nothing. The hint names the shafts of the unit.

### J016 - A brake that does not hold

`safe brake` promises that the joint stays where it is without any supply. That takes a brake that a
spring closes, on the shaft of the drive or behind a gear on it: a part with `param holds`, the Nm that it
holds without supply; on a joint that slides they count as `lead` makes newtons of them. A motor whose wires are shorted is no brake: it slows a fall down and holds
nothing, which is `safe damp`. The brake also has to hold the arm in its hardest pose, see J014; the
friction of the gear is not counted.

### J017 - Two gears where there may be one

The shaft that a `drive` takes is the slow side of a gear in the device, a part with `param ratio` between
the ports `in` and `out`, and the `drive` has a `ratio` of its own. Both count. That is right for a belt
behind a gearbox, and wrong if both say the same gear.

### J018 - A link and its solids weigh something else

`body Base` in a link says what it is made of, and its `mass`, `centre` and `inertia` are what the machine is moved with. They differ by
more than 2 % of the mass, 1 mm, or 5 % of the largest moment of inertia. The help is the line to write. Prints count as full.

### J019 - The whole body and the links are not the same

`body Arm` in the machine is the assembly in the order in which somebody builds it, with all joints at 0 and in the axes of the link that
stands still. The links stand where the joints put them. A solid of a link is not in the assembly, or more than 0.2 mm from its
place there; or the assembly has one that is made and in no link. Mostly `at` or `turn` of a joint is wrong. What is bought and only in the assembly,
such as a pivot, is no mistake.

### J020 - A stop that does not cut

Something can still give a net a voltage that `cuts` does not allow, above it or below. There are three answers:

| | what is left after the press | |
|---|---|---|
| J020 | a way through ordinary parts: wires, contacts that stay closed, resistors, coils in the line, transistors and regulators that the stop does not turn off, whatever level pins have | an error |
| J024 | only small ways, see there | a warning, "nobody can tell" |
| J021 | none | what it rests on |

Both kinds of ways are looked at with the worst that can be:

- every pin of a controller or another chip has any voltage up to that of its supply, whatever the firmware is, unless it can
  only pull down; the supply has up to 1.1 times what `net V3V3 3.3V` says, where it says so;
- every other contact is open or closed, and what a `stimulus` sets has the worst value of its range. What a machine sets with `set` counts as
  set; a resistance that the model of a part changes while it runs, such as that of a thermistor, may be none at all,
  and a voltage that it changes may be all that the pin bears; a threshold that it changes in a chip counts as none. What heat takes from the
  threshold of a single transistor is in the quarter of the next line;
- a transistor conducts unless its gate surely stays below a quarter of the threshold in its model, a regulator likewise with
  its enable pin, a bipolar transistor below 0.3 V; an N channel lifts its source no higher than its gate less that quarter;
- a field-effect transistor has a capacitor from its gate to each of its other ends, and whatever else moves one of those takes the gate along
  by the share that `cgs` and `cgd` in its package give: a switch behind pulses of 24 V opens at every pulse, though a resistor holds its gate;
- a coil with a transistor, a pin or a switch in a chip at its end, be it behind resistors, diodes or a shunt, has any voltage there, as in a
  step-up converter: that of a relay or a motor too. One of a regulator that keeps its net has not, and one of which neither end has a voltage
  without it lifts nothing;
- a regulator gives its voltage above its third pin, whatever that one has, and a battery of which only a program knows the cells
  1.2 times what its net is named for;
- a capacitor with an end that something moves, a pin, a contact, a converter or transistors that keep each other going, is a pump: with two
  diodes a pin that toggles holds a gate up for ever. Each end counts as lifted and lowered by the highest voltage there is.
  Beside ground, a supply, a net that at most 10 ohm join with one, or the output of a linear regulator that nothing switches a capacitor
  does nothing. Those few ohms are a wire only as long as all that draws behind them takes less than half a volt away: with a lamp or a
  transistor there the net goes up and down; behind a diode nothing stands still, which is how a doubler works. What lives on one supply alone cannot lift
  that one. What a pump inside a chip makes stands in its package (docs/PACKAGES.md, "Parameters that the search behind a stop reads");
- a motor or another coil between bridges, whose transistors have diodes to the supply and from ground, and which gets current from
  nowhere else, not through a resistor either but for the last case below, gives no more than that
  supply. That it does not lift the supply itself is counted on, and J021 says so;
  A Zener diode above that supply, with nothing but diodes before it, does the same, only higher by a tenth more than its volts and by what the
  current of the coil makes in it. An open contact between such a bridge and its coil leaves an end that touches nothing: that end may have any
  voltage, and it reaches no net, unless anything but coils and contacts is at it. What a pin of another supply gives such a bridge through a
  diode and a resistor of R ohms is no more than V²/4R watts; with the resistors to ground at the supply that lifts it to the root of these watts
  times their ohms, and no higher. J021 names the diodes and says how high;
- a chip looks at everything from its own ground pin: once a contact takes that away, what lifts it lifts all pins of the chip;
- a diode lets back four times the current of its model, as on a board 20 degrees warmer: at 1 Mohm that of a Schottky diode opens a gate;
  a zener lets all through that is behind it, because microamperes come long before its voltage;
- a pin has a diode to its supply, to each one of the chip if its package does not say which, and a regulator one from its output
  to its input, unless the pin bears more than one and a half times what the supply does. These may be there or not: they lift a
  net, and never hold one down;
- a passive pin of a chip that its package says nothing about is joined with the others of that kind;
- boards whose grounds no wire joins may have any voltage against each other.

Resistors count with the value that the source gives them. The message names the way from
the source to the net, the help what keeps it open. What usually works is the contact of the button
in the supply itself, or between the gate of the switch and all that turns it on, with a resistor
that turns it off. A pin that measures the net can feed it too, and needs a resistor to ground
beside it. A button that only the controller sees does not count.

A chip can stand in the way too, if its package says so (docs/PACKAGES.md, "Parameters that the search behind a stop reads"):
an AND gate with `low-while-low` `Y: A B` holds its output low while an input is low. That input has to stay below 0.5 V, held by
a resistor. The output then pulls down with twice the resistance in its package, so whatever else pushes the net up may still win:
a pin of a controller, for instance, that has no resistor between itself and the net.
It pulls only while the chip has its supply. That counts as there if it comes from outside through wires, diodes and plugs, and
through regulators and transistors that nothing moves: their inputs hang on supplies and resistors alone. It does not if a transistor
can join it with ground, or if a fifth of it is lost in the ohms and diodes before it by what draws there: each
chip 50 mA, an estimate, and what hangs behind a step-down converter by its volts less, with half of the power lost in it. If a
pin of the controller can switch it off, the output holds nothing, and a resistor to ground has to.
An inverter (`inverts` `Y: A`) turns low into high, and a second one turns it back. High counts between them only if both have
the same supply and nothing but inputs hangs on that net: a pin of a controller, a resistor or a plug there could pull it down.
A line that a button lets rise counts as high as well, if resistors to the supply of the inverter hold it there at the `vih` of the input or above
and nothing else has a say on it.
A load switch (`open-while-low`, or `open-while-high` where its input counts the other way round) and a relay (`contacts`) are open while
their input is low, or high, or their coil has no voltage.

A pin gives no more than its absolute maximum, and an `output` or `bidir` no more than 1.1 times the highest voltage of its
`operating`. A switching regulator with its coil keeps the net that it feeds at 1.1 times what the
source says of it, if nothing but resistors comes to the pin that measures; J021 then says so.

Where the numbers do not settle, a net counts as alive. A net may be alive for this search and dead on the bench, because no firmware
does what is assumed.
The other way round is an error in Nihilo.

### J021 - What a stop rests on

Nihilo has looked for a way that keeps a net of `cuts` alive while the button is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching, and has found none. Whether the button
stays pressed by itself is a matter of the button.

**This is a search and no proof.** Two readers who looked for its gaps built 15 and 20 circuits of which some version of Nihilo said J021 although the net
stayed alive. What they found is repaired or stands in docs/LIMITS.md; there are surely more that nobody has found.
It speaks of a drawing and is no certificate: somebody who knows safety still has to look at the machine. Never looked at are

- how long it takes: capacitors keep their voltage for a while, and a motor that turns feeds back;
- what leaks through open contacts and through transistors that are off;
- the voltage lost in the wires between boards, but for the sentence about grounds below;
- a jumper, a test clip or a foreign plug on contacts that the drawing leaves open, and solder where it does not belong;
- a contact that welds, a part that ages or breaks: the help says which ones matter, and two failures at once are not looked at;
- water, dust, sparks, heat, lightning, radio and what comes through the air from one trace to the next;
- numbers in a package or a source that are wrong.

The help lists all that keeps the net alive if it fails alone:
contacts that stay closed, transistors, resistors that break, diodes and capacitors that become a wire, chips ("and its supply": also if only that is
gone), wires and plugs of cables that open, and the insulation between two wires beside each other.
Capacitors between such a supply and ground are among them: if one becomes a wire, whatever holds the net has nothing to hold it with. Up to
three are named each, of more the number and the first three.

"Solder between two pins that lie beside each other ends it as well" names pairs of pins of chips, transistors and plugs whose pads are at
most 1 mm apart, where one of the two has another voltage because the button is pressed. A stop with two ways that both hang on one wire
is found out here. Each pair of nets is named once, at the first part that has it. It is a hint for whoever lays out the board and
whoever looks at the finished one, and changes nothing about the answer: a resistor in the line, another order of the pins or a net in
between takes a pair off the list.

"Counted is that ..." names what nobody can see in the source and was taken for granted: that a supply that somebody
sets gives no more than a tenth above what its net is named for, that a switching regulator keeps its net, that the supply of a
chip that holds something is there, that nothing is put into a plug or on a row of pins that is empty in this machine and joined
with what is cut, that a resistor of at most 0.1 ohm to ground never bears more than a hundred times its power, and that the
grounds of two boards differ by less than so much where one holds a gate of the other: 7 A in 10 m of
0.75 mm2 are 1.6 V, and open a transistor.

"X is either high enough for the chips on it or gone, whatever leaks into it" stands there where the stop takes the supply of a
chip away that would hold the net: both cases are looked at, what lies between them is not. The search takes it for granted only
if after the stop no pin of a controller can tell the regulators and transistors on the way to X what to do, nor feed it through
less than a few ohms. While X falls it is for some milliseconds in between, and a chip below the lowest supply of its datasheet
does what it likes.

A chip holds a net only while it has a supply. That counts as there if it comes from a supply outside through wires, a few ohms, diodes
forwards, regulators that are surely on and transistors that are surely open: an input is high from its `vih` on, counted with what diodes
take off the supply before its divider, an enable pin of a
regulator below 0.5 V switches it off, and what a gate gives to a transistor follows from `low-while-low` and `inverts` in its package.
Where that cannot be told J024 comes instead of J021. Behind diodes at least two thirds
have to be left, and as much as the packages of the chips ask for. What only may be a diode, one within a regulator and one that has to break
down feed nothing.
Everything that firmware can turn on counts as turned on. If that takes more than the `amps` of a supply outside, or more than five times
what a fuse, a shunt, a bead or a diode in the line is made for, the stop is looked at twice: with this supply or this part as it is, and once it
gives nothing any more; J021 says "X gives its volts or nothing". What lies between the two, a supply that sags and still
gives something, is not looked at, and neither is which single part matters while it gives nothing.

Backwards a diode lets through what it `leaks` at 25 °C, or what its model says if that is more, four times as much on a warm board. That is all up to its
rated `volts` where its package says both, and up to a tenth of its breakdown voltage where it does not, as with zener diodes.

All this happens on paper. Where the simulator shows that a net stays alive (J023) the simulator is right. J021 says which scenario presses the button, and there the nets are measured (J023).

### J022 - A stop that takes nothing away

Whatever firmware does, the net stays within what `cuts` allows before the button is pressed, too. So finding it there afterwards
says nothing, and J021 does not come. Mostly another net is meant, or the supply that feeds it is missing in the machine.
If the net is drawn with volts, `net OUT 12V`, the help says that nobody sees how they get there: then the supply is missing, or the
search does not understand it. `order.md` and the page of the machine begin with this warning as with J024, for nobody can
tell whether the stop cuts.

A source of the world outside, such as `world/adapter`, counts as there and as giving the volts of the net at its output and a tenth
more, whatever switches and regulators its model has inside.

### J023 - A stop that does not stop

A scenario presses the button of a stop, and once `within` is over a net has a voltage that `cuts` does not allow: measured from
then until the button is let go, the scenario changes a wire or a part, or it ends. This is an error whatever the scenario
expects, and where J021 says that the net is cut do not trust it here. Mostly a capacitor holds the net for longer than `within`,
of which the search says nothing: give it a resistor, or the stop more time. If it is not that, either the search or the simulator is
wrong, which is an error in Nihilo.

`nihilo sim` and `nihilo redteam` look whenever a scenario presses such a button. `nihilo fab` presses each one that no scenario
presses once by itself, in the longest scenario, and order.md lists what it saw.

### J024 - A stop of which nobody can tell

No way through ordinary parts leads to the net after the press, but a small one does that the search cannot rule out:

- what is inside of a chip: the protection diode from a pin to a supply, whether the datasheet shows one or not, and passive pins of
  which the package does not say what is between them;
- a capacitor or a coil that something moves, which is every kind of pump;
- what a diode or a zener lets back;
- a gate or an input that no resistor holds: it keeps what it had;
- a chip that holds something with a supply of which nobody can tell: a regulator with an input that does not reach the `vih` of its package
  or has none there, a transistor that a chip opens of which the package does not say how, two or more transistors in a row from that supply
  to ground, unless the package of the chip that drives both says `keeps-apart`, or loads that ask
  for more than the `limit` of its regulator, or than the `amps` of its rating where it has no `limit`. The stop is then
  looked at a second time without that supply, and the help says which it is;
- a chip with an input that the button lets go of, where its package has none of `open-while-low`, `open-while-high` and `low-while-low` for what
  that input does, and a part without a supply through which its program lets what it likes, such as the transistor of a coupler;
- a way through ordinary parts of which only the bounds say that so much gets through. They count a pin, a transistor and a diode as
  firm whatever hangs behind them. Where at most some dozen parts have a say, the circuit is solved as it is for every place of its
  contacts, pins and supplies, each on or off, with the resistance that the package of a chip gives for its outputs. If the net stays
  within `cuts` each time, nobody can say that the stop fails, and nobody has looked at what lies between on and off.

The message names the source, the way and the highest voltage, the help what would end it. The net may well be dead, and often is:
these are the worst numbers of parts that mostly do better. Nothing is stopped by it, and nothing is promised: `order.md` and the
page of the machine begin with it. A resistor of some kilohms from the net or the gate to ground is often enough to get J021 instead.
Hundreds of volts in a circuit of 24 V are a sign of a converter with a coil whose output no net gives a voltage: nobody says then where it
ends. The help names the converter; `net MADE 12V` between the coil and what follows, a diode for instance, tells it.

With J020 the help names at its end how high the net can come through both kinds of ways, if that is more.

### J025 - A stop under firmware gone mad

`nihilo redteam` (`nihilo redteam mad` for this alone) does not argue from the drawing as J020 and J021 do, but runs the machine.
Every controller gets a firmware that does the worst it can with the pins that are wired: all open, pulled up, low, high, at 25 kHz
in step, every other one against the rest, each alone at 25 kHz or high with the others low, each alone low with the others high, for 2 ms
each. While no pin toggles it goes on for as long as a net behind a resistor and a capacitor, or a gate behind a resistor, moves by more
than 1 mV in 2 ms, up to 500 ms: both are choices of ours. "Each alone" is the pin of the same number of every controller at once. The button is pressed, all pins stay low for what `within` allows, and then everything comes once more, at last all pins high for 50 ms and 25 kHz for as long.
Converters go by the mean of their pulses. Only where a capacitor leads from a switching pin to something else than ground or the
chip itself is every pulse computed, for that can pump: such a machine takes minutes instead of seconds.
The message says for how long after the press that went on, in how many patterns, how long pins at rest were held, and which nets still
moved when that ended. That is a trial of so many moments and no more.
Supplies that a scenario sets have the highest voltage that any scenario gives them. A net that stays within its limit is tried
once more with a tenth more and once with a tenth less from all supplies of the bench, within the range of their stimulus.

- An error: a net of `cuts` has a voltage that is not allowed. The message has the worst voltage and the least that suffices for being
  beyond the limit, tried pin by pin on a machine whose pins rested until the press, and if nothing suffices there, after all that the
  pins did before it, which the message then says. If no pin suffices alone it names the pattern that showed it first.
  A transistor whose gate rests where one piece conducts and another does not (S002) is tried with the lowest threshold of its
  datasheet as well, and the message then names it. If the net falls while all pins rest, it says so: then capacitors need longer
  than `within`, or a smaller resistor beside them.
- A warning: the net gets there only while nothing draws from it, and 10 kohm to ground keep it within its limit: it may just keep its
  charge. Or the gate of a transistor hangs in the air after the press, so that 10 Mohm draw it back to where it was: the machine may
  stop, or not for as long as the gate keeps its charge. The same holds if such a gate is only on because leaks have charged it: held where it was by 10 Mohm the net stays within its limit. Or it gets there for a moment only, never longer than 20 us at a stretch and in no pattern for more than a hundredth of its
  time; the message has the peak, the longest time and the share, for whoever reads it to judge. The 10 kohm, the 10 Mohm, the 20 us and the
  hundredth are estimates of ours and no rule of any standard. A rail that jumps when a short on it opens can take the gate of a
  P channel along.
- A note: the highest voltage that the net had, how long the pins were held, and which nets still moved after 500 ms, for what those would
  do later nobody has seen. If it was as low before the button was pressed, the message says that this shows nothing.
  Else it says what happens once the button is let go of: the net comes back by itself while all pins are low, it comes back if
  firmware wants it, or it stays off. A button that locks holds a net off that would come back; one that springs back does not, and
  then only a circuit that stays off, or firmware that waits for a new command, keeps the machine still. Whether it locks stands in no
  source, so this is no warning.

J023 is the same thing seen in a scenario that presses the button.

Only the nets of `cuts` are looked at. A stop that cuts the enable lines of the drives says nothing of another supply, of servos on it, or of
an arm that falls once its drives let go.

That firmware gone mad found no way does not mean that there is none. It cannot see a beat that comes from outside, boards whose
grounds no wire joins or only a thin one, and chips without a model. Two or more pins that have to differ from the rest, a pin that needs another rhythm or longer than 50 ms of it, a gate that needs longer than 500 ms, a resistor at the end of its tolerance or a transistor whose package does not know the
range of its threshold stay unseen, too. So the search in the circuit and this both have to be content. `untouched` in the data names the wired pins that this firmware cannot move, such as those of a debugger.

### J026 - Links that hit each other

`sim` lets bodies pass through each other. After each scenario of a machine it looks at the recorded motion, as exactly as the solids of
`body` are drawn, or at the `box` and `cylinder` of a link without one. The error names the moment, the angles of all joints then, the two solids
that meet first, and how thick what the links share gets: the smallest measure across it. Nothing after that moment would happen like this. Give a
joint a smaller `range`, take another way, or make a link shorter. What stands around the machine belongs into its `scene`.
Where a `pad` of the link that hits it sinks into a box of the scene, the link may sink as deep.

- Two links on one joint are not compared: they are made to be in one another there, and the `range` has to keep them apart.
- No point goes farther than 2 mm between two looks, so what is thinner can pass a corner unseen. Less than 0.1 mm counts as touching.
- "Not judged" as a note: solids that stand in each other while all joints are at rest, and links of which nobody says what shape they have.
- As a warning: something moves more than 5 mm from one recorded moment to the next, and nobody knows its way in between.

### J027 - A scenario takes a joint beyond its limits

`speed` and `torque` (of a slide `force`) say the most that a joint may ever do, and `sim` holds every scenario to them, whatever it
expects itself. The scenario fails if

- the gear gave the joint more than its `torque` for 10 ms or longer, or, where the `drive` says its `stiffness`, for any moment;
- the joint was more than 2 % faster than its `speed` for 10 ms or longer while its drive did work on it.

A warning, and no failure: a joint that is too fast because it falls or is moved; and a blow shorter than 10 ms through a gear of which nobody says
how far it gives way. Such a gear is reckoned as rigid. Run against a stop it takes all the momentum of the rotor in a single step of
the bodies, and the number says that there is a blow but not how hard it is. With `drive .. stiffness 500Nm/rad` it does: a rotor
that counts J at the joint and turns with w winds the gear up to about w times the root of stiffness times J.

R015 is the same under an attack of `nihilo redteam`.

### J028 - A range that no joint reaches

`check`, `solids` and `fab` turn every joint of a machine from rest to both ends of its `range`, all others at rest, and look at the solids of
`body`, or at the `box` and `cylinder` of a link without one, as J026 does. The error names the first angle at which two links stand in each
other, how deep they get, and where they are free again, if they are. The hint has the widest range around rest that is free. A joint without a `range` is turned
by 180° both ways. Links on both sides of one joint are compared here as well, but for solids that are in one another at rest, as a shaft in its hub, or hit each other within 1° or 1 mm of it,
as two boxes that only show what turns. `check` and `solids` name those pairs, and links without a shape, as not looked at.

Two shapes from files (`file` in a `solid`) that lie in each other at rest, with no third one on a link between them, are a thigh in its hip: the
error comes where they do so more than 1 mm farther from the axis that turns than at rest, and says how much farther. These are looked at with one
joint away from rest only.

As a note: two joints at the ends of what each can reach alone, all others at rest, and links stand in each other. No `range` prevents that. The note names four pairs, and `--json` has all of them in `data.pairs`, with angles in rad or m.

As a note, too: one joint alone takes the machine into its `scene`, from which angle on, in `data.scene`. A hand has to get to its table, so it is no error. Not looked at for a machine that is `loose`.

What is not looked at: three and more joints away from rest, and what lies between the ends of two. No point goes farther than 2 mm between two looks,
and less than 0.1 mm counts as touching, so a gap that is too small for a screw head or a cable is not told.

### J029 - A joint that is to brake, and a stop that takes the brake away

`safe damp` says that the shorted windings of the motor slow the joint down, and `safe hold` that its drive holds it. Both take a driver that is
awake: a stop whose `cuts` names an input or the supply of that driver, or a net that a cable joins with it, opens all its transistors, and the joint turns freely, an arm down
to the table. Looked at is the chip whose outputs lead to the windings, or to the gates of the transistors at them, and a servo itself.
With a relay or a switch at the windings nothing is said, for that may short them. `safe coast` is the honest word for such a joint;
`safe brake` needs a brake (J016).

### J030 - A pair the wrong way round

A cable joins the first wire of a CAN or RS-485 pair with the second one of another board. Compare
the contacts of both connectors.

### J031 - A bus without its terminations

A CAN or RS-485 bus is a line with 120 ohms between its two wires at both ends and nowhere else.
ISO 11898-2 allows 100 to 130. Counted are resistors from wire to wire, also two in a row as with a
split termination, in the units where the line ends; one behind a switch counts if the switch is on:
say so with `set end.position 1`, or for a row of levers with the sum of those that are on. A CAN bus
without any does not work and is an error, everything else a warning. A line that branches into more
than two ends echoes: lead it from unit to unit, in at one connector and out at the next.

### J032 - Two with the same name on one bus

Two I2C parts on different boards have the same address, or two servos the same `id`, which is an error. Or two units of one
device share a CAN, RS-485 or servo bus and have the very same firmware, so that nothing tells them
apart: give each its number, `drive1: Joint24(NODE: 1)`, and take it as the address. Levers do as well
if they lie at pins of the controller and the machine sets them otherwise for each unit: `drive1: Drive { set addr.number 1 }`.

### J033 - Two outputs on one wire

Outputs on different boards push against each other, most often because `tx` leads to `tx`. One of the
two boards has to swap them, or the cable.

### J034 - A bus that is too full

The frames that `bus` lists take more of its time than `load` allows, 80 % if nothing is said, each counted
at its longest. Above 100 % it is an error: they do not fit. What is left free is needed: a frame waits until the one
on the wire is over, and one that was disturbed is sent again.

### J035 - A bus that cannot be like that

`on` names a net where nothing speaks CAN, RS-485 or a serial line on one wire, for instance the side of the
controller; or the rate is above what a transceiver bears; or the frames are longer than CAN FD allows.

### J036 - A bus that knows no rest

A terminated pair on which nobody sends falls together, and a receiver between its thresholds reads
noise as bytes. Either resistors hold the wires apart, in one unit only: with 120 ohms at both ends and
3.3 V, 390 ohms from the first wire to the supply and from the second to ground make 0.24 V. Or every
receiver is of the kind whose datasheet promises a high output at 0 V. The voltage is computed from the
resistors on all boards, without what the receivers take.

### J040 - Shapes from files stand in each other

The solids of two links, each a `file`, share room while all joints are at 0. As an error: a third link with such a shape is between them, or they are on
different legs, so nothing excuses it. As a warning: they are neighbours, and lie in each other around their joint, as outer forms do that a designer has drawn
before hollowing them out. Two printed walls cannot be at one place: an opening is missing. How far from the axis they may do so while the joint
turns is said by J028. Not said of what is drawn in the source, where a shaft in its hub is meant.

### J041 - A recorded way that the machine cannot go

`nihilo motion --play FILE` reads a way that something else has worked out, a gait from MuJoCo for instance, and the file does not fit the machine:
a column that no joint has, a line with too few numbers, a time that does not go on, a turn of the base that is no unit quaternion, or a joint
beyond its `range`. The way is played all the same if only a range is broken. What hits what on it is said by J026.

### J042 - Nothing was pinched

A scenario puts something into the gap of a joint with `pinch`. As an error: the joint had already closed too far for it, so the thing was forced
in, and its force is not that of the machine. Put it there earlier, or let the scenario begin with the joint open (`pose`). As a warning: the joint
never came to it, and what the scenario expects of the force holds without having been tried.

### J043 - A gear without play

A note: a `drive` has numbers of a gear, such as `ratio` or `efficiency`, and not its `backlash`. `sim` then turns the joint as if the gear had none. A
real gear lets the joint go to and fro, printed ones and cheap gear motors by degrees, and a program that waits for an exact angle, or takes a motor that
turns without its joint for a fault, may work here and fail on the table. `backlash 0deg` says that none is meant. It is not asked of a `drive` that names
only a shaft, though a servo has a gear inside.

### J044 - A machine in air that it was not made for

A machine that stands in another one says in its `limits` for which `ambient` it is made, or is taken to stand in a room of 15 to 35 °C, and the machine around it stands in warmer or colder
air. Give the inner one the range that it will meet and check it alone: its devices are judged by their own limits.

### J045 - Something in the scene that nothing can touch

`sim` lets the machine go through what is in its `scene`, but for a `pad`: a ball on a link that touches boxes, cylinders and the ground. Without a pad on any link the hand goes through.
J026 says so for each scenario in which it happens, and cameras do not see through it either. This warning says it before.
Where a machine has a camera, what stands still and no single joint takes it to (J028) may stand there to be seen, and gets no warning.

### J046 - Something loose with nothing under it

A link of the `scene` that says `loose` stands at the beginning over nothing: no table, no other thing and no `ground`, so that it falls for ever. Mostly a place was measured from
another point: `loose at` is the origin of the thing, on which a `cylinder` or a `box` stands, in the world in which the base of the machine is at 0.
What a robot carries needs a `pad` of a link under it.

### J047 - Two things in the scene stand in each other

Something `loose` begins within a table, a link or another thing. The simulator would throw the two apart. `loose at` is the origin of the thing, on which a `cylinder` or a `box` stands:
on a table whose `box` is 20 mm high and stands `at 300mm 0mm 190mm` a cup has its place at 210 mm.

### J048 - Rods that do not let the joints stand like that

A `rod` has its length, so joints that it ties together do not stand each where it likes. As an error: a scenario gives a `pose` to joints that cannot be together, or there is no
place at all within the ranges; the message says by how much which rod is too long or too short. Leave out the `pose` of those that the rods move, and they follow: first those
without a `drive`, and the others only if they must. As a warning: a joint does not come to the end of its `range`, for a rod holds it before. The stop of the source is then none that
anything meets, and firmware that trusts in it drives the rod against its own length.

### J049 - What a rod bears

`check` lets the machine stand still in every pose that the rods allow and adds up what each rod bears under the weight: more than its `force` is an error. A rod with `round` and
`material` also bends aside if it is pushed too hard (Euler's load, both ends free to turn): an error if the weight alone does it, a warning if it is less than the `force` that the source
promises. Without a `force` a note says what the weight does. Blows and what motors push beyond the weight are not in these numbers.

`sim` tells at the end of each scenario how hard every rod was drawn and pushed, and the scenario fails if that was more than 2 % beyond its `force` at any moment, or if a rod was pushed
beyond Euler's load. It needs no time to break, unlike the gear of a joint (J027). `motion.csv` has the force over time in a column `rod NAME.force`, in N, less than 0 where it is pushed.

### J050 - A rod that cannot do anything

Both ends of a `rod` are on one link, or on links that no joint moves against each other: then it holds what holds already. Or its ends are at the same place while all joints are
at 0, and as its length is their distance there, it has none. Put the ends on links that move, or shift the 0 of a joint.

### J051 - A belt that does not get there

`over` behind a `drive` names a joint that does not lie between the link with the motor and the joint that the belt moves, or one whose axis goes another way. A belt
runs between parallel axes. Say where the motor is mounted (`on shank at ..` in the block of its unit), name the joints on the way, or give the joint behind a corner
a motor of its own.

## Firmware and simulation

### S001 - An expectation did not come true

The scenario promises something the simulated device did not do. The message has what
was seen instead. Look at the nets involved (`nihilo sim NAME --wave NET`) and at what the
device says on its console. What parts, and the world around the device, remarked in this
scenario stands with the first expectation it broke, and often is the reason: three remarks, first those of parts
that are wired to what the expectation is about, and of each part one before any has a second. A controller remarks
that its serial input listens with another baud rate than the one that comes, and that a pin it converts has more
volts than its converter can tell. Change the expectation only when it is wrong, and say so.

When the firmware has driven pins high to which nothing is connected, the first broken promise of a run names them:
the wire is missing, or the program uses another pin than the device.

### S002 - A part reports a fault

The model of a part saw something its datasheet forbids: a bus clocked too fast, a
command sent too early, a timing that was not kept. The real part may work, now and then.
Where the scenario is about that fault, say so: `expect fault PART "text" by 2s`.

Where a controller did wrong itself, the function and the line stand behind the address: ``illegal
instruction 0xffffffff at 0x044e (in `go_wrong`, fw/main.c:5)``. That is where the instruction stands, not who called the
function. Nothing stands there for a finished image, which has no sources. The instruction `0xdefe` on an Arm core and `0x0000`
or `0xc0001073` on a RISC-V is `__builtin_trap()`: the program itself gave up there. A driver does so when a unit of the chip
does not answer, most often because `main()` and an interrupt both use it (see `hal_every()` in `hal_timer.h`).

It is a warning, and the scenario goes on to be judged by its promises, if the scenario itself has opened
a contact of a part around the device before, and nothing but signals lies between that contact and the part
that complains: a wire that is cut on purpose leaves an input at a voltage that its datasheet forbids. What
a part does not survive is S003 all the same.

Where current went through the protection of pins into supplies of the device, the help names the nets it
came from. That is what to look for if somebody finds a voltage on a supply that is off.

### S003 - Beyond a rating

During a run a pin or a part was driven beyond the absolute maximum of its datasheet:
voltage, current, current through the protection of a pin (5 mA where the datasheet says
nothing), heat, or the temperature of the chip on the hottest day that `limits { ambient .. }`
allows. Heat and average current are those of the worst second, however long the scenario goes
on. Each is reported once, for the run in which it was worst.

The `amps` of a capacitor with `esr` are held against the effective current, the root of the mean square, for that is what makers
limit. It has to go on: what counts is the least that each of three stretches in a row had, of an eighth of the run or a second,
and of a run of less than two seconds only the second half. What fills or empties the capacitor once is over by then. Most makers allow less below
100 kHz; the program does not know by how much, so the number in the package is that of its datasheet at 100 kHz.

The `amps` of a step-down converter are what it gives: they are held against the mean current into its coil, not against what it takes
from its supply, which is less by as much as its output is lower. The peak in that coil is not held against `peak-amps`: the converter ends it itself,
and into a short it goes up to that current again and again. A load that asks for more than `peak-amps` for less than a second is not told of.

With a `heatsink` on the board a chip is an error only if it got too warm in the middle of it. Where it lies nobody knows before
the board is laid out, so what would be too much without the heat sink is a warning, and `P001` of `nihilo fab` decides.

A capacitor with a plus (`need polarity` in its package) is judged the other way round as well: 0.1 V more than its maker
allows breaks it. That is certain where one of its ends lies on ground.

No moment may have more than the peak current. Of a rectifier whose rating has a `surge` time that is the peak of half
a sine wave so long, and what is shorter may be higher: by the `I2√t` that makers state down to 0.1 ms, up to three times as
high. So a diode may charge the capacitors behind it when the plug goes in.

Volts count from the ground pin of the part, as in its datasheet, also where that is not the
ground of the device: a chip that guards a cell stands on the cell's minus. Those of a gate count from the
source, and the highest of every step counts, however short: a transistor for 8 V whose gate is pulled to
ground from 15 V does not outlast a microsecond of that for certain. A resistor between gate and source and
one before whatever pulls divide the voltage, or a Zener diode of less than the limit holds it. A bipolar
transistor bears some 5 V backwards between base and emitter: a diode from the emitter to the base takes the rest.

### S004 - More supply current than allowed

The average over a scenario, or over its worst second, exceeds `limits { supply-current .. }`. It is what the sources
of the harness give that lead to a supply of the board, through switches, cables, fuses or resistors up to 10 ohm. What
feeds a neighbour on the bus, or puts a voltage to an input, is left out; if no source leads to a supply, all count. A battery
counts where it is the only one that feeds the device: beside a charger it may take more than it gives.
`nihilo sim NAME --who NET` lists who takes how much from a net and who gives it, over the scenario and over its last
second, when a device that sleeps is asleep: the most first, resistors that somebody forgot among them.

### S005 - The stack runs into the data

RAM holds the static data at its lower end, and the stack grows down from its upper end.
In this run they met. What happens then depends on what was overwritten.

### S006 - An input at a level nobody guarantees

The voltage of an input went back between `vih` and `vil` and returned without the input
switching. The simulated chip took it well; the datasheet does not promise that another
piece does. Typical causes are slow edges, noise coupled into a long wire, a weak driver.
Inputs that measure a voltage are left out, and those that compare it with their supply (a `vil` of 1 or
more times that); so is the time in which the supply of the input comes up or goes down. An input that has just
switched and falls back by less than a hundredth of the way between the two levels is not counted, nor one that goes
up behind its supply; one that stays where it is while its supply rises past it is.

### S007 - An expectation that nothing judges yet

The scenario of a machine expects a temperature that nobody can tell: the part is not on a board and
its model does not say how warm it is, or the board cannot be laid out. Or it expects a camera to see a link: nobody says where on its board
the camera stands, on which link its unit is, or what shape the link has that it is to see. Nobody knows whether it came
true, and the scenario is `NOT JUDGED` even if all else held.

### S008 - A motion that was not solved to the end

In some steps of a machine's scenario the forces between its bodies were not found as exactly as asked for, and
the motion after them may be off. Joints that are driven far beyond their range and links that weigh
almost nothing beside their neighbours do that.

### S010 - C code does not compile or link

Message and place come from clang. Firmware may use the freestanding headers (`stdint.h`,
`stdbool.h`, `stddef.h`), `hal.h`, `board.h` and the drivers of the packages in use; there
is no C library, and so no `printf` and no `strlen`. `hal_text.h` has what of it a small device
needs: `memcpy` and its kind, the length of a text, comparing two, and numbers to text and back.
`nihilo explain hal_text.h` shows it. The same code is used for the behavioural model of a package.

Firmware consists of files of the project and its packages. One that lies elsewhere is refused
however it is included, and so are `.incbin` and `.include` of the assembler: nobody would
notice when such a file changes.

If clang ends without a result, by a signal for instance, most likely the memory was full.

### S012 - The firmware does not fit

`data` holds the memory, what the firmware needs of it and what is available: all that the
chip has, or less if its linker script keeps a part. Both numbers are null if only the
linker knows them; the message then says how many bytes are missing. RAM counts static
data only; the stack comes on top, and the simulation reports when it runs into static
data. In flash, look for large tables first, then for `float` and `double`, whose
arithmetic takes one to three kilobytes on a processor without instructions for it.

### S013 - The firmware cannot be translated

The simulation runs firmware as translated code, and knows the instructions of RV32I and
RV32E with the extensions M, C, Zicsr and Zifencei, flash and RAM as two memories that do
not overlap, and an image that starts where the flash does. The package of the
microcontroller asks for something else, or the image holds more code than any
microcontroller of this kind: millions of instructions.

### S015 - A motor without the one shaft that it turns

An element `pmsm` or `dcmotor` turns the shaft of its part, so the part has exactly one pin that turns,
`port out shaft { shaft PIN }`, and no second motor. Two motors on one shaft are two parts whose pins are joined.

### S016 - A signal feeds a part

More than 1 mA went into a part through the protection of a signal pin, for more than 0.1 s, because the signal was above the supply of the part. Typically the part is switched off, or its supply comes later, while others
go on talking to it. The current then raises its supply: it may stay half awake, not reset when its
supply returns, and draw from a battery that should rest. Switch the signals off together with the supply, use a part whose
data sheet allows inputs without a supply, or limit the current with resistors in series. Of less than 1 mA it is reported when it keeps
a part going whose supply is off: at the end of a scenario, over its last second, the supply has more than 1 V and less than 95 % of what its net is made for, and
signals of the part lie above it. The pull-ups of I2C do that to a sensor behind a switch.

### S017 - A pin of a controller floats

In none of the scenarios anything held the level of this net: there is no resistor to a supply or to ground, nobody drove it, and the
firmware switched on neither the pull-up nor the pull-down of the pin. A button to ground is the usual case: while nobody presses
it, the input reads what the last charge or the nearest radio leaves there. The simulation shows a steady level
then, which is luck. Add a resistor, or use `hal_pin_mode(PIN, HAL_IN_PULLUP)`. A pin that the firmware does not use should
be driven low, or not be wired.

### S018 - Nothing ends what a hung program goes on doing

The device moves something, works a relay, or switches through a transistor that the firmware steers half an ampere and
more, or 10 mA if a diode leads from the transistor to the supply: that is there for a coil, and a valve or a lock counts by what it lets pass, and in no scenario a watchdog ran: neither one of the controller nor a chip with a pin `WDI`. A program that hangs, by a
mistake or by a spark, leaves the motor running and the heater on until somebody pulls the plug. Start the watchdog
when the program has started, and feed it at one place in the main loop, not in an interrupt: that goes on when the loop
hangs. This is a note; a relay on a module or a transistor behind another one is not recognised.

### S019 - Two grounds too far apart for a signal

The current that a unit takes comes back through the ground wires of its cable, and puts its ground above that of the unit
that feeds it, or below when it feeds back. What one of them sends as a low arrives that much higher at the other. More than the receiver's largest low, less
the 0.4 V that an output may have itself, is too much. The number is the largest current of the run over the
resistance of the ground wires, added up from unit to unit. Take more or thicker ground wires, a shorter cable, a supply of its own
for what draws the current, or a pair of wires: RS-485 bears 7 V between the grounds, CAN 2 V.

### S020 - The simulation cannot go on

The equations of the circuit have no solution at this moment, whatever the step. The
message names some nets of the part of the circuit where that happens, and the parts whose
currents do not settle: look at these first. Usual causes are two ideal sources against each other, or an
element with an absurd value. It also ends when a model tells the circuit of something later than its own
moment and the next one is earlier: "asked to go back". That is a mistake of the model or of Nihilo.
"A diode leads in both directions" at a temperature: it stands for an ideal one, and the 2 mV that a junction loses for each
kelvin are more than drops across it. Write `tc_v 0` in its package.
"The currents at ... do not add up" is always a mistake of Nihilo: parts of the circuit that are solved at their own
pace disagree on the charge that went from one to the other, and rather than show voltages that no device has it stops.
Below 1 uF to ground, 0.3 V at the net, or 1 mA in the mean nothing is said. The session answers nothing else from then on, but it can go
back to a snapshot that was taken before.

### S021 - The simulation died or answered nonsense

A simulation is a program of its own, compiled from the runtime, the behavioural models
and the firmware. It has ended, has been silent for too long, or has written something
that is no answer. The message closes with the last thing it said; `data` holds how it
ended and the end of its standard error. The usual cause is a mistake in a model: a
callback that never returns, a wild pointer, a pin that does not exist. If something
outside has killed the simulation, it was most likely the system because memory ran out.
The session is over. A new one can go on from a snapshot that was taken before.
Silent for too long is 60 s without any sign, or 60 s of its own processor time without an answer: a computer
that has little left for it makes it slow, and that alone is no verdict.

### S022 - The simulation was asked for something impossible

A net, part, stimulus or device that does not exist, a moment that is over, a value that
is not a number or not within its range, a snapshot of another image. Nothing has
happened, and the session goes on as before.

### S023 - The simulation does not get on

A million events come within 10 microseconds, because a model wants to be woken again and
again within no time, or because the circuit does not come to rest. The message names the
moment.

Or nobody wants to wait so long. That is only said of a device which `redteam` attacks, in
which the production test plants a mistake, or which `evolve` makes up: it swings so fast,
for example around the supply voltage at which a chip starts, that a processor would need
more than about six seconds for each of its seconds, and ten times as long as for the device
itself in the scenario that keeps it busiest. How much there is to do is counted, not timed, so every machine gives up at the same
point. Whether the device works is not known then, and it counts as one that does not.

The session can go back to a snapshot.

### S024 - A watchdog reset the controller

The program did not feed the watchdog in time: it hung, or it slept for longer than the watchdog waits. The chip then
starts again from the beginning, perhaps again and again, and a scenario that only looks at voltages may pass all the
same. The message names the first moments and the last one. A scenario that tries the watchdog on purpose says so with an
`expect` of a text that arrives after the last reset, such as what the program prints when it starts; then there is no
warning. A supervisor beside the controller that pulls its reset pin is not counted.

### S025 - A pin tells less apart than the simulation knows of its net

The package of a converter says with `resolution` how small a difference it tells apart, and its net is solved
that finely. But what the net has from a supply that moves, for example through a divider, it hears of only when that is off by
50 µV, or by the resolution if that is more. The message says how much of that reaches the pin, or the difference
to the pin that follows the supply most alike: a bridge does not notice it. A divider with one net between is put right
whenever the pin looks, and is never meant. It counts the way
through resistors and switches only and says nothing where a diode, a transistor or an amplifier is part of the net. `--exact` changes nothing about it.

### S026 - The mean of a bridge and its pulses

`fab`, `redteam`, `evolve` and `sim --fine` take the mean of a period where a converter or the bridge of a motor drives a coil: a second
of a converter is half a million pulses, and to compute each would take a quarter of an hour. Whether the mean is good
enough for this circuit is looked at in two short stretches of the scenario that takes most from the supply: the one in which the last supply
comes up, and the one with the heaviest load. Both are computed from the same state once by the mean and once pulse by
pulse, 3000 pulses of the fastest bridge long, with the pulses of the slower ones as many as fall into that time.

The message names the supply whose mean voltage differs most and how far it swings from its lowest to its highest voltage in the second half
of the stretch: pulse by pulse that is its ripple, which the mean does not have. It also names the part whose heat differs most.

It is a note if the mean voltages of all supplies differ by at most 10 % of what they are declared as, and a warning if one
differs by more. Then the coil may be too small, so that the current reaches a limit within a pulse, or the control
swings. `nihilo sim <scenario> --exact` computes every pulse of the whole scenario, and `--wave` shows them.

A part that gets more than its rating in the pulses, and not in their mean, is `S003`: that is an error, and nothing is packed for a
factory. The resistor of a snubber is the usual one. What counts is the heat and the current of the whole scenario and what the pulses
add to them in the stretch: a capacitor that is charged once in it is no matter of the pulses.

### S027 - Nothing holds a gate

The gate of a field-effect transistor is a small capacitor that hardly leaks. When its driver lets go, a contact opens, or
a plug is pulled, it keeps the voltage it had: a transistor that was on stays on for minutes, and one that was off is switched by a
finger or a radio. The message names the net, when it was let go, for how long, and the voltage from source to gate that stays there. Put a resistor of 10 to 100 kΩ
between gate and source, on the board of the transistor and not behind a plug. The simulation keeps the charge as well, without any leakage.

It is told when the transistor conducts for a millisecond like that, or when its gate hangs free for a tenth of a second with more than a volt
across the transistor. A resistor, a closed switch, a pin that is driven or pulled, another
transistor and any supply hold a gate; a diode does not. Whether a second transistor at the gate conducts is not asked.

### S028 - Two transistors conduct together

Two transistors lie one above the other between a supply and ground, and both conducted at the same moment, more than ten
times in one run and with more than 10 mW of heat on the average of it: the current goes from the supply straight to ground. The message says how often,
how long the longest time lasted, and what flowed on the average of that time. The motor or the coil gets less than it should, and the transistors get warm. The gate
of one of them is still charged when the other one comes on: make the pause of the timer or of the driver longer than
the gate takes, take a smaller resistor in front of the gate, or put a diode across it that discharges it. The first few times count for nothing. A stage inside of a
chip, bipolar transistors and a pair whose supply net says no `power` are not looked at. That the transistors
bear it is judged by S003.

### S029 - The battery is empty before its time

`limits { lasts 10h in NAME }` promises how long a full battery lasts if the device goes on as it does in this scenario.
What the battery holds, over its average current in the scenario, is less. The scenario should show an ordinary day,
sleep included: what the device takes while it comes up counts for much in a short one. Left out are that a battery
holds less at a large current or in the cold, that it ages, and that the device may stop before it is empty; what a
motor feeds back counts as if it were drawn. The message comes too if nobody can tell: no battery feeds the device in
that scenario, or it is being charged.

### S030 - A line that nobody ends

Some parts of a test bench, such as a node of a CAN bus, do nothing with a text before its line has ended. What the
scenario has sent to this one last does not end with `\n`, so it was never put on the wires. End the text with `\n`.

### S031 - An input hangs between the levels while the chip sleeps

The input stage of a digital pin is two transistors, one towards each supply. A level near one of them closes the
other; in between both conduct a little, and current flows as long as that lasts. While the core works nobody notices.
In deep sleep it is many times what the rest of the chip takes, and a cell that was to last for a year lasts for weeks. The pins that the message names
were digital inputs in deep sleep, and either nothing held their net, not even a pull of their own, or what
held it did so between the two guaranteed levels. After a reset most pins of a controller are just that, also those without a wire: before it sleeps, give each
of them `HAL_IN_PULLDOWN`, `HAL_IN_PULLUP`, `HAL_OUT` or `HAL_ANALOG`. How much
current that is stands in no datasheet we know of; docs/LIMITS.md says what the model of the chip takes for it. What stays unknown is not reported: pins of
parts without a model, and circuits with amplifiers.

### S032 - What was held had not moved

A scenario blocks a joint or presses a stop, and until then the joint, or everything that has a drive, stood still. What it expects after that,
such as `expect rest`, holds without any merit of the machine. Often the motion began later than the scenario believes, or not at all:
an `expect speed` or `expect angle` before that moment tells. If the machine is to be held before it starts, nothing is wrong.

### S033 - It was true from the beginning

`expect angle hinge 10deg..21deg by 2.5s` asks that something comes until then, and in a scenario that begins at 20
degrees it is there already: a device that does nothing keeps this promise too. Take a range that the start lies outside
of, let the scenario begin somewhere else, or say `from .. to ..` if it shall stay as it is. The same holds of `by` with
the pixels and the colours of a display, which is dark when the scenario begins. Of a promise in `at 3s { press sw; expect lit oled 200.. by 1s }`
the beginning is the press: what was lit before it does not show what the press does.

### S034 - A serial input listens at another rate

What comes to a serial input has another rate than the one it is set to, by more than 3 to 5 %, so that nothing it
hears is what was said. Where the two are far apart it hears nothing at all, not even an error. The message names both
rates as the simulation measured them. Firmware that tries one rate after the other until it understands something
gets the message too: there it says what the search began with, and may be left as it is.

### S035 - Firmware takes a pin away from the debugger

SWDIO or SWCLK of an STM32, or the one wire of the CH32V003, has another job from the firmware within a second of its start, and
still has it at the end of the scenario. The first program gets into the empty chip, the second does not in the usual way:
when the probe asks, the pin has already gone. All pins analog to save current does the same. Take another pin,
or let the firmware wait for a second before it takes this one, which lets a probe in after every reset. Otherwise
the probe has to hold the chip in reset while it connects, so its reset pin must be within reach. A
program that gives the pin back is not blamed.

Not asked of the ESP32-C3: its ROM takes a new program over the serial port or USB when IO9 is low at a reset,
whatever the firmware does with the pins of USB. The RP2350 has pins for the debugger alone.

### S036 - Memory that is worn out within a year

Each erase wears flash, each write an EEPROM, and datasheets promise a number of them: 10 000 for a page of
flash in an STM32, 100 000 for a sector of a flash chip or of the ESP32-C3, about a million for an EEPROM. Firmware that writes the same
place every 10 ms has used up a million in 2.8 hours. The warning comes if the same place was written at least four times
at even distances until the end of the scenario, nothing has happened to the device since the first of these four, and it
would not last for a year of this. Write only what has changed, gather it, or go round over many places.

Writes that come more seldom than that a scenario sees four, and those that follow what somebody does, are not judged.
Of an EEPROM four bytes are one place, of flash what is erased at once.

### S037 - Two outputs work against each other

One output drove a net high while another one drove it low, for more than 5 us in all over one run. Both names stand in the message, how
often and how long, when the longest time began, what flowed from one to the other and which voltage that left: with two equal stages it is
half the supply, which no input reads for sure. Both get warm, and each may be the one that breaks. Let only one of them
drive at a time: the chip select or the enable of the others, the direction of the pin in the program, outputs with an open drain and a resistor
to the supply, or a net of its own for each. Overlaps of less than 20 ns do not count, for outputs that take turns on a wire need some
time to let go. An open drain that lets go, a resistor that pulls and a supply are no outputs here. An output behind a resistor of its own
and one on another board are not looked at.

### S038 - A pair of wires is not let go

The driver of an RS-485 transceiver has said something and stays on until the end of the scenario, while its input rests:
over the last second, or what of a short scenario stands for that. As long as it drives the pair nobody else can talk,
and the answer to a question is lost. Only drivers that firmware switches are looked at: one whose `DE` is tied to the
supply is meant to talk alone. Take `DE` low when the stop bit of the last character is out, not when the last
character has been handed over.

### S039 - A part does not say how finely it measures

A model read a voltage of less than 5 mV and never a larger one in any of these runs: against ground, or against its other half. Only pins that have one are looked at: `INP` and `INN`, `T+` and `T-`, `AIN0` and `AIN1`.
The package of the part has no `resolution` behind these pins, so their nets are solved as all others are, to some 10 uV. That is
too much for a load cell, a thermocouple or a shunt: a scale showed 482 g for 500 g. Write `resolution` behind the inputs in the
package, with one step of the converter at its largest gain or its noise if that is more, and the nets are solved to a tenth of it. Whoever does measure no finer
than 10 uV writes that, and the message is gone. Asked
of parts that hear and answer on digital pins, and not of a pin that the part feeds itself: an amplifier or the output of a
converter from numbers to volts reads back what it does, and nobody computes with that. S025 tells when `resolution` is there and the simulation cannot keep up with it.

### S040 - A supply has another voltage than the one written down

`net V3V3 3.3V` stands in the source, and in every run in which the harness feeds the device what it is made for this net ends more
than a fifth away from it and never stayed within 5 % of it for 1 ms. All rules of `check` believe what is written, so what they said of the
parts on this net holds for a voltage that it does not have. Usually the two resistors at the feedback of a regulator do not fit; or the
net was given another voltage later, and its line was forgotten. Repair the one or write the other. A net that varies, `8V..30V`, is held
against both its ends. Not looked at: a net that stays below half of its voltage in all runs, which may be switched off; one that a
source of the harness feeds directly, see C003; one that supplies a part with a ground of its own; and the output of a bridge, on
which one writes the most that it gets.

### S041 - A promise counts on a chip that takes nothing

A chip of the board has its supply and takes less than 100 pA from it while the scenario promises a small current with `expect current`,
up to 10 mA, or at the end of one that says how long a battery `lasts`. No chip takes nothing: one that is switched off still takes 0.1 to
50 uA, and in months in a cupboard that is the whole battery. Its package describes the chip at work and is silent about this. It is told where 100 uA for each such
chip, an estimate, would break the promise, and where the promised current is what feeds the chip; elsewhere nothing is said. Look for the
shutdown, standby or quiescent current in the datasheet, add its highest value to what `sim` shows, and write it into the `model` of the
package, for example as `load off VIN GND amps 5uA` that the model of the part switches. Not looked at: what flows backwards into the output of
a chip whose input is dead, chips whose current nobody counts, and promises beyond the first ones that ask for 64 voltages at a time.

### S042 - There is no small form for this part

`nihilo small` replaces the circuit of a board by a simpler one that keeps its firmware, its plugs and what people see and hear. For the
part in the message there is no rule: a bridge of two switches goes by the mean that the coil or the motor behind it makes of its pulses, and this
one has neither. Such a device can be played in full only, with `nihilo sim`.

### S043 - The small form differs from the device

A scenario was played in full and in the small form, and something that has to be equal is not. The message names both. Equal have to be: whether
each promise is kept, the words, lines and order of texts, the messages of parts, the pictures, and in scenarios without any other reading how often
each line goes up and down that a controller drives; and no line may come more than 1 ms earlier or
later, or 2 ms from the first line on that has another number of characters, as `-10.0` for `-9.8`: a program that waits for its end waits for one tick
more. The current of the supply and that of each battery may differ by 5 %, or by 1 uA, and so may a number in the message of a part, such as the volts per millisecond
at which its supply comes: that is a word of the simulation, which no firmware reads. What an instrument beside the device shows, such as the torque of a motor
on its bench, by 2 % of the most that it shows, on the average of the scenario. A number in what such an instrument says itself, such as the watts that an ear beside a
loudspeaker hears, may differ by one in its last digit: 0.0135 W is 0.013 or 0.014. That is a part of the `harness` that has pins and none that hears a bit or reads a voltage; what a
terminal shows are the words of the firmware, and not one letter of them may be another one.

What a converter tells the firmware may differ by one step, for two voltages that are as near as one likes can lie at both sides of an edge
between two steps. If that is all, the form is the same. Of the full runs with coarse and with fine tolerances it is enough to be the same as one, at this moment
and at each of the three below.

If it is not, the program asks what chance does. In which part of a turn of the firmware a key is pressed or a wire is cut is chance on the bench as well, and
1 ms earlier or later is the same moment here. So the scenario is played four times in full and four times in the small form, with all that happens in it 0, 187.5,
562.5 and 625 us later; these lie in four parts of a millisecond as well as of a period of 50, 100 or 250 us, of the control of a motor. Then every reading, every number in a text and every number in a frame of a bus has to lie where those of the full runs lie at the same
place, one step more at either end: a step of the converter, the last digit of the text, 1 in a frame. Everything else has to be equal at each of the four moments.

Readings are counted from the last event, and before the first one from the reset. An event is what the scenario changes from one moment to the next outside, a
wire, a load, a knob, and what the firmware does to the gates of a bridge: it begins to let them pulse, or sets them to a level and leaves them there for more than 2 ms.
The k-th reading behind an event is held against the k-th behind the same event and never against its neighbours. The events have to be the same
ones in the same order, and what the firmware does to the bridge comes as many readings after the last thing that the scenario did as in one of the four full runs. A
bridge is known by the `bridge` port of its driver, at outputs of a controller that lead there straight or through a resistor.

Behind the first pulse of a bridge the control of a motor carries some tenths of a step of noise into the current, and even two full runs whose events lie some
microseconds apart cannot be held against each other reading by reading. So for a device with a `bridge` port at a controller what a converter tells, and the numbers in texts and frames, are
compared with every stimulus `noise` at 0 in both forms; all the rest is compared with the noise on, as above. Before the first pulse the numbers are held to the same range, that of the full runs with coarse tolerances at the four moments and of the one with fine ones at the first. Behind it four more full
runs measure, with all events 156.25, 218.75, 593.75 and 781.25 us later, between those four in each of these periods. Over all pins and moments together the small runs may have twice as many
numbers beyond the range of the four full runs and one step as the measuring runs have, and none more than one step farther out than the farthest of those; none if those
have none. `nihilo small` writes both counts, which say how sharp this comparison is.

Two things are held closer behind the first pulse, each small run against the full run of the same moment. The readings of a pin averaged over every whole 10 ms behind an event may
differ by one step, or by twice what they differ between a measuring run and a full one. What an instrument beside the device shows on the average of the scenario, such as the torque of
a motor on its bench, may differ by 0.5 % of that average, by 0.1 % of the most that it shows, or by twice what it differs between those full runs. That one is there because a control that
is told too small a current makes it larger until its readings are right again: then only the motor tells.

A promise of which the full runs say now that it is kept and now that it is not is listed as one the full run itself is not sure of; it counts neither way.

How far a number in a text goes with one step of a converter hangs on the program: one of 10 bits behind a divider may print a step as 4 mV. So if only such numbers are still
wrong, the scenario is played in full twice more, with every reading one step higher and one step lower, and what these two print counts as well. That holds for numbers in
texts and for nothing else, no moment, no promise and no frame, and `nihilo small` writes which scenarios needed it.

A number in a text or a frame may be another one only after a converter has told another one. A frame of a bus that a computer shows as text, `181##1000F`, has
numbers as bytes, and nobody says which they are: what differs without a gap is taken for one. The displays are looked at every 20 ms. A picture may come one look
earlier or later, and one that is just being drawn is made of the one before and the one behind; quite another picture may be there only after a converter has
told another number, and only if one of the full runs has shown it. `nihilo small` writes how many numbers differ and by how much. A converter that sits in
another chip, as in a monitor of currents on a bus, counts as one of the controller does. Behind one whose model does not tell its numbers all of them have to be equal.

The full run is the judge, so this small form must not take the place of the device in anything larger. Nothing in the source is wrong by that. Simulate the
device in full, and tell us: a rule by which the program makes such forms does not hold for this circuit.

### S044 - There is no small form that may be used

`nihilo small --play` plays a device in its small form alone. It does so only if `nihilo small` has compared the two for exactly this source, firmware,
packages and program, and found them equal in every scenario that it played. What it found stands in `build/small/form.json`; scenarios that are played
one after the other add up there. Run `nihilo small` again after each change.

### S045 - A scenario leaves what the small form has been tried with

A small form is known to be right for the voltages of supplies and plugs, the currents taken from the supplies and the ambients of the scenarios in which it
was compared with the device in full. It counts as tried up to 2 % and 10 mV, 5 % and 1 mA, and 1 °C more than that. The message says when the scenario went beyond that, where, and with what
number. The scenario was then played in full from its start, and the verdict is that of the full run: nothing is wrong by this, it only took longer. To make the range wider, write a scenario that goes there and run `nihilo small`.

In a large machine (S055) a board that meets more than in its own scenarios is first tried alone with just that. The message then says with what its small form was not the same as the board, or that no trial came so far.

### S046 - A program comes to its rest much later than it is used to

Between two rests, `hal_idle()`, a sleep or any `wfi`, the firmware once worked for 10 ms or more, and for ten times as long as it does elsewhere in that
scenario. Whatever its loop looks after has waited as long: a key, an edge that it counts, the next step of a controller. `sim` tells the time and when it began;
look there for what takes so long. Cut the work into pieces with `hal_idle()` between them, make it cheaper, or let an interrupt do what cannot
wait. If nothing waits, for example while the program shows its first picture, nothing is wrong. A scenario promises a limit
with `expect busy ..2ms`.

Not looked at: the time before the first rest, programs that never rest, scenarios in which the program `hangs` by order, and what an interrupt does
while the program works: it belongs to the same time.

### S047 - A pin is switched that is no output

The program has given a pin another level, with `hal_pin_write()` or in the register of the outputs, and the pin has never been an output nor
belonged to a peripheral until the end of the scenario. A real chip does nothing then, and says nothing: the lamp stays dark. Make the pin an output
first, `hal_pin_mode(.., HAL_OUT)`. The level may come before that, so that the pin begins with the right one. A pin of a bus is not made an
output but begun with its bus: `hal_i2c_init(BOARD_BUS, 400000)`, `hal_spi_init()`, `hal_uart_init()`, and the help says which. Only the select line
of SPI is an ordinary output. `sim` tells the time of the first
such write.

Not noticed are a level that the register holds anyway after a reset, which is low, a write that changes several pins at once, for so do
operating systems when they start, on the CH32V003 and the STM32F103 a level that chooses the pull of an input,
and on the CH32V003 one that belongs to the debugger.

### S048 - The full joint does not do what its numbers did

In a machine that is too large to be computed in full in minutes the joints are a few numbers each, and those pressed hardest are played in full for a second (B012). This one went
another way there than the numbers had it, by more degrees than its file of numbers allows (`follows`), or it had stopped by itself at the end. So the motion of the
whole machine is not to be believed either. Or whoever leads the joints led one another way than `joints.toml` has it, or not at all. The help names the run: `state` and `fault` are what the firmware of the joint tells of itself. Order it slower, or correct what `joints.toml` and the numbers say it can do.

### S049 - Something in a scenario was not judged

The machine was moved with joints of a few numbers each, and this is what such a run cannot tell: what a program that leads the joints does if nothing can stand in for their boards (B012), volts, currents and temperatures of boards,
a joint that nobody can play alone, a cable that is cut, or an expectation that holds by less than those numbers may be off, 10 mm and 2 degrees for how a machine stands and for a joint what its numbers were
measured to be off. The scenario has not failed, and nobody says that it passes. `--whole` plays all boards in full.

### S050 - A page was made without its long scenarios

`view` without a package and `view --page` play the scenarios of up to 60 s before they write the page. A longer one is not played for it: the page has no record of it, lists it under
"Not run", and on the page of `view --page` plays it live when it is chosen, with the simplified circuit, and says that nobody has compared this with the full one in that
scenario. `nihilo sim` and `nihilo fab` play it to its end and judge it; `nihilo small` compares the two forms in all scenarios, and the page knows of that afterwards.

### S051 - Nobody has judged what a transistor bears at once

A transistor that opens slowly, into a short circuit or in front of a large capacitor has volts across it and amperes through it at the same time. How many of both it bears, and for
how long, says the diagram "safe operating area" of its datasheet and no number that a package has: its highest current, its volts and the heat of a second may each be kept while it dies
within a millisecond. This note names a transistor that turned more than ten times as much into heat within 20 ms as it gets rid of in that time for good. It says neither that it
bears this nor that it does not. Look for the volts and for the time in the diagram; the current at so many volts is there for a case at 25 °C, and a warm one bears less. For a bridge
that switches often the heat of its edges is missing without `--exact`.

### S052 - Scenarios in which a pin comes off were left out

`cut u.PIN` in a scenario needs a switch at that pin, so `sim` and `fab` compile a program of its own for such scenarios, play them and judge them. Whoever goes by all scenarios
of the device as it is built, `redteam`, `faults`, `evolve` and `small`, leaves them out and names them here. What they promise is not judged under attack. `faults` breaks each
pin by itself anyway.

### S053 - The same simulation gives two answers

What a simulation has answered once is kept and not worked out again. With `NIHILO_ANSWERS=check` some of it is asked again all the same, and
something came out that is not what was kept. The message names the question, the moment and the simulation. This is a fault of Nihilo and never of the
device, or somebody has changed files below `build/cache/answers`: please report it. The new answer is kept in place of the old one, and
`NIHILO_ANSWERS=off` uses none.

## Layout, enclosure, physics

### S054 - The simplified circuit of a page was not compared

`nihilo view --page`, and `view` without a package, put a simplified circuit into the page and hold it against the full one first. This takes about six times as long as playing all
scenarios. If the simplified circuit reaches less than five times the clock, that is many minutes, so the page is made without: whoever plays it reads
that the simplified circuit has not been validated against the full one. `nihilo small` compares the two, and the next page uses
what it has found. The pace is counted in the first three seconds of the first scenario, or fewer if they are much work, and not timed, so it is the same on every computer.

### S055 - The boards of a large machine were played in their small form

A machine without joints whose boards would take more than about ten minutes in full, counted as the seconds of all its programs together, is played by `sim`, `view` and `fab` with every
board in its small form. Each board is judged alone, in full, by the faults, attacks and scenarios of its own; what is asked here is what the boards do to each other: who hears whom, what
stands on a display, what happens when a wire is cut. Before that the small form of each device is compared with the device in full, in all its own scenarios (S043), once for each program. Where a board
meets more in the machine than it has alone, such as the current of another board that it feeds, it is played alone once more, in full and in the small form, with that current, that voltage or that temperature. The
message says in how many scenarios and trials the two were the same. Nothing is said of what flows in single parts in the machine, how warm that makes them (P001), what moments of a current are, which chip another board keeps half alive through a signal (S016), and how far the grounds of two boards are
apart (S019): `nihilo sim --whole` plays every board in full, which may take hours. Where a unit has macros of its own, its small form was compared without them, and the message names the unit; what it meets (S045) is tried for it all the same.

### S056 - A large machine was played in full

The boards of this scenario could not be played in their small form, and the message says why: a device without a scenario of its own, one whose small form is not the same (S043) or does not
exist (S042), a stop that is pressed, or a promise about volts, amperes, a temperature or a fault, which only the full circuit knows. The verdict is as good as any, it only takes long. What `nihilo small` says in
the directory of the device is where to look.

### F001 - The parts do not fit on the board

There is no arrangement that keeps the parts, screws and wishes of the source clear of each
other. Make the board larger, allow parts on the solder side (`place .. bottom`), or give up
a wish that takes room. Some wishes come from the compiler, such as a capacitor close to its
pin; the message says so and names the rule behind it. `data` holds the places of the best
arrangement, `arrangement`, and `fab --draft` draws it into `build/draft`: there it is seen what stands in whose way.

Parts whose places are given and that stand closer than 0.5 mm need another `part-gap` in `rules`.

A socket that reaches over the edge has its pads close to it. Where `edge` in `rules` wants more
than that, the socket fits nowhere, and the message says how much it can keep.

### F002 - A connection is not made

The router found no way for this net and says so. `data` lists the missing connections with
both of their ends. What is in the way is what the least disturbing way for the first of them
would have to push aside: the nets that lie there and the place where it meets the first, in
`data` as `obstacle`. If it names nobody, no order of the tracks would help: pads, holes, keep-outs
and the edge leave no gap wide enough. Move parts apart, let one of them turn or change sides, or allow finer
tracks in `rules`: the hint names some that the factory makes for the same price. With them boards
around a chip with pins 0.4 mm apart come out complete that lack connections with the usual ones.

### F003 - The layout is damaged

The layout contradicts itself or the design: coordinates that are no numbers, a part without a
place or with two, an outline that crosses itself, copper that claims to be one net and hangs
only on pads of another, a connection listed as missing where there is one. What is damaged is
left out or, where only one reading is possible, corrected; the rest is checked as usual. Make
the layout again. If Nihilo itself made it, this is a mistake of the placer or the router.

### F010 - Copper too close to copper

Two nets come closer than `clearance`, and the factory may leave copper between them. The
place is halfway between the two, the message tells how much is missing. When several nets are
too close to one part, it is the part that has to move. When everything keeps `clearance` and
that is not enough, `help` says what to write in `rules`: thicker copper needs wider gaps. The
same goes for the other rules.

Above 30 V the voltage between the two decides: 0.3 mm under the solder mask up to 100 V, 0.64 mm
between bare pads of two parts, 0.1 mm inside, more above, by table 6-1 of IPC-2221. The voltage is
that of the supply or what `volts` says in `net`; one of the two may be off, and a signal without
`volts` counts as ground. Between the pads of one part, and for tracks within 0.25 mm of the pin
that they leave, `clearance` is enough. The router keeps to all of this, so what is found in a layout
of ours is mostly two parts that stand too close.

### F011 - Copper too close to a hole

A drill wanders by up to 0.1 mm and must not cut foreign copper: `hole-clearance` around pegs,
screw holes and the plated holes of other nets.

### F012 - Copper too close to the edge of the board

The edge is milled, and the mill wanders. `edge` stays free of copper all along the outline.
The same code tells of an unplated hole that breaks through the edge or leaves less than
0.3 mm beside it.

### F013 - Holes too close to each other

The wall between two holes is thinner than `hole-to-hole` and may break. This holds within one
net as well: two vias side by side are one too many.

### F014 - Copper too narrow

Narrower than the rules or the factory allow: a track, the hole, size or ring of a via, the
hole or slot of a pad and the ring around it. No plated hole is narrower than a tenth of the
thickness of the board, because the plating does not get into it. Or a neck, where two pieces
of one net meet with less than the width of a track: the round end of a track that only touches
the rim of its pad, an area squeezed between two others. Let the end of a track lie inside the
pad; widen or close a neck. Holes, slots and pads come from the package of the part. Copper
thicker than 35 um wants wider tracks and rings; the table is in [FAB.md](FAB.md).

### F015 - A net is in pieces

The copper of a net, holes through the board included, does not hang together. The message
names the pads of each piece, `help` the shortest way between two of them, `data` all of them.
Copper narrower than the narrowest track does not count: where nothing else joins a net, the
message names the place.

### F016 - Two nets touch

Copper of two nets is joined; this board would be a short circuit. Nets are read from the
copper itself: a track belongs to the pads it touches.

### F017 - Copper in a keep-out

Some packages keep the board below them free, such as the sensor that must not feel the
temperature of the copper. A track may end on a pad of the part itself, but not cross the area.
Around screws the board is kept free on both sides, because their heads scratch through the
solder mask. An area leaves a gap around a pad with a hole, also one of its own net, and only
four spokes cross it: solid copper on both sides would take the heat away from the iron.

### F018 - The web of solder mask is too thin

Between two pads stays less solder mask than the factory can print, and solder flows from one
to the other: 0.1 mm, on white and black boards 0.13 mm, on copper thicker than 35 um 0.2 mm.
Or a via is so close to a pad of its own net that solder runs into the hole and is missing at
the pad. Or an opening of the mask comes so close to copper of another net that it may uncover
it. Choose another colour or a smaller `mask-margin`, or move the parts or the via.

### F019 - The silkscreen cannot be read

Letters that an opening of the solder mask or the edge of the board cuts, that lie over each
other or over the lines of a part, or that are smaller than the factory prints; a dot beside
pin 1 that would be cut. Without the dot nobody can tell which way round the part goes.

### F020 - Parts are in each other's way

Two parts need the same place on the board or run into each other above it, one hides what must
be seen or pressed on another, or a part is in the way of a screw or reaches over the edge. A
socket may reach over the edge that it faces, not over the others. Bodies need 0.3 mm of air
between them, above and beside each other. In an enclosure two sockets also stand in each
other's way when their plugs, grips included, do not fit side by side, and so does a body
less than 0.2 mm from where a plug passes the edge.

### F021 - A placement wish is not kept

The source says where a part or a text goes, and the layout does not do it; `misses_by_mm`
tells by how much. A part on the solder side that nobody sent there counts as well: it costs a
second pass at the factory. So does a socket that does not reach through the edge of the
board, because no plug goes in; a round edge is taken as the chord over the width of the socket.
Relax the wish, or make room for it.

As a note it names a part that is soldered by hand and has no designator on its side: whoever
fits it cannot find its place on the board.

The name of a pin finds no place where the pins are closer together than letters are high: no
place is closer to it than to its neighbours. Name the part (`text .. near`), or say where the
text goes (`text .. at`).

Texts beside parts and pins are printed last, onto the finished board: whoever moves one waits for no new layout. Only when one finds no room
there is the board laid out anew around them, and that is said while it happens.

A wish that cannot be kept even with nothing else on the board is F001.

### F022 - A display does not stand upright

A display without a stated place is laid out with its picture upright, seen with the lower edge
of the board towards you. This one found room only when it was turned, or `edge` turned it: its
longer side goes along the edge. Nothing is wrong if the device is held that way. State the
angle, and nothing more is said: `place .. at .. rot ..`. For an upright picture make the board
larger, or give the display its place with `rot 0deg` and let the other parts make room.

### F023 - Two signals are no pair

`pair A B 90ohm` asks for two tracks side by side whose width and gap follow from the stack-up;
docs/FAB.md says how. Either no width and gap within `rules` gives so many ohms, or more than
3 mm of the way for each of their pads are laid otherwise. Let the pads of both ends face each
other in the same order, with room between them: `place` with `at` and `rot` for the parts at both
ends and for what lies between. Where edges take longer than the way there and back, as
those of USB at 12 Mbit/s over a few centimetres, nothing comes of it: leave `pair` out. Where a
controller speaks that and neither track is longer than 100 mm, F023 and F025 to F027 are warnings.

### F024 - A voltage taken at the wrong place

`sense u.SN at shunt.B` says that `u.SN` measures at the pad of the shunt. Its copper reaches other
pads on a way that does not lead over that pad, so the current of others flows through it and their
voltage drop counts as measured. It needs a track of its own to the pad; areas of the net, ground
included, keep away from the pin and the track.

### F025 - One signal of a pair is longer

The two halves of a signal arrive one after the other, and what is left between them is noise. `pair
A B 90ohm within 0.127mm` says how much they may differ; without it 1.27 mm, which suits USB 2.
USB 3 and PCI Express want 0.127 mm. Measured from pad to pad along the shortest way.

### F026 - A pair that changes the layer apart or alone

The vias of a pair belong next to each other, and a via of ground belongs beside them: the current
in the plane below has to come along to the other layer.

### F027 - Nothing below a pair

The current of a fast signal flows back in the plane next to it. Where that has a gap or a border
between two supplies, it takes a detour, and the pair radiates and reflects. Counts on boards with more
than two layers.

### F028 - Ceramic where the board bends

A ceramic capacitor of the size 1206 or larger is less than 5 mm from the edge of the board or
from the head of a screw. Boards bend there, when they are broken out of the panel or screwed
down. The capacitor cracks, nobody sees it, and later it is a short circuit. The compiler keeps
away where it can. The distance is an estimate, and only capacitors whose model says that they
lose capacitance under voltage are known to be ceramic.

### F029 - A stated current has too little copper

`net .. amps ..` says what a net carries. The compiler sends all of it from one contact of the net
that is made for much to another, in the copper that it has laid, and somewhere that gets more than
30 K warmer than the board (P003). Up to twelve other arrangements were tried, and this is the best.
Between which parts the current really flows nobody has said, so this is on the safe side and a
warning; P003 judges the currents of a run. Between 10 K and 30 K it is a note, and nothing else was
tried for it. More room helps: a larger board, `layers 4`, `copper 70um`.

### F030 - Dearer than the limit

One device at the quantity in `limits`, or at that of `cost .. from ..`, costs more than `limits { cost .. }` allows: parts, bare
board, assembly, enclosure and screws, as docs/FAB.md adds them up. Setting up the line is
shared by all pieces, so small quantities are expensive. `check` says it, and `fab` before anything is played, where it is so
wherever the parts come to stand and without the case; the rest is known with the layout. Of printed plastic only the material counts:
a service that prints for you asks for its work as well, and the limit does not know it.

### F031 - The scenarios need more copper than the source says

In a scenario a net carries more than its `net .. amps ..` states, or it states nothing and more
flows than a track of `power-track` carries. The board has room for it all the same: the amperes in
the note are those that the layout was made for, a current of a second counted as the smaller lasting
one that asks for as much copper. What no scenario shows nobody knows, a motor that blocks for
instance. Whoever knows it writes the line of the note into the source, with the larger number.

### F032 - A spark has a long way to what takes it

A TVS diode, or another part whose datasheet names the spark that it takes, is connected to a contact of a connector,
but more than 10 mm of copper lie between the two. A spark rises to 30 A within a nanosecond, a millimetre of track has
about 1 nH, so each adds about 30 V to what the part lets through, and everything connected there gets them. The red
team reckons without these millimetres: its R002 holds for a part right at the contact. The compiler puts such parts
there on its own, unless the source or the room does not let it, and lays the track from the contact to them first where
it would be longer than those 10 mm. The second distance is that of the two in a straight line: where both are alike,
only another place or another part helps. The limit is an estimate; where an area leads there, the straight line counts.
Whether the track passes the part before it reaches the chip is not checked.

### F033 - The diode behind a switch stands far from it

A note. When a chip in the supply opens (`param open-while-low` or `open-while-high` in its package), the current of a cable or a motor behind it flows on, through a
diode from ground to the output, and the copper between the two kicks as the cable does: about 1 nH for each millimetre, 1 V for each when
1 A stops within a nanosecond and 10 mV within a tenth of a microsecond. The output of the chip is pulled below ground by that much more than by the diode
itself, and few of them bear more than 0.3 V. Makers ask for the diode close to the pin and give no number: 10 mm are an estimate. Where an area
leads there, the straight line counts. Diodes that nobody has put there are not asked for.

### F034 - Fewer vias than the source asks for

`vias 6 near r1.2` in `board` asks for six vias on the net of that pin within 3 mm of its pads. They come last, when everything else has its place:
nothing moves for them, so a board stays the same when one asks for more, and where there is no room they are left out. The message says how many are
there. Leave more room around the part, or ask for fewer: `docs/FAB.md` has how much one via carries.

A part through which the current of a net with `amps` flows on into ground gets as many ground vias as that current needs without being asked, as
far as there is room.

### F035 - Ground says nothing of its current

A net with `amps` hands its current on to ground through a part, such as a shunt or a transistor, the source says no current of ground, and no
scenario that has run brings as much: either none has, or the motors run only in the scenarios of a machine. The board is then laid out and
judged for what follows from the nets beside ground: each part that hands current on, to each plug, as much as both bear, and all of them at
once. `report.md` has that current in its table of supplies, with the word that it is the source's. Write `net GND ground amps 12A` if you know
better. Where the current of a scenario is larger, that one counts and this note is gone. If the current has no way that can be told, as with
a single plug, the message asks for `amps`: a draft may leave ground a neck between the areas of the others.

### F036 - `nihilo.board` cannot be read

The finished board of the device stands in this file, and something in it is not what Nihilo writes: a merge left its marks, somebody changed a
line, or a newer version of Nihilo wrote it. Nothing is laid out instead, for that would be another board without a word. Take the file back
from your version control, renew the program, or delete the file to have the board laid out anew.

### F037 - The kept board no longer fits

A note. `nihilo fab` writes a board that passed into `nihilo.board`, and from then on that is the board: neither a new version of Nihilo nor an
empty cache moves anything on it. Where the source or the currents of the scenarios have changed, the rules judge it again, and as long as it
passes it stays, with its texts set anew if need be. Here it does not: a part has no place on it, a connection is missing, or a rule is broken,
which the message names. The board was laid out anew. `nihilo fab` writes the new one once it passes; until then the file keeps the old one.

Most of the copper is poured into the room that parts, tracks and vias leave. It lies in `nihilo.copper`, which nobody needs to read. Where
that file is missing or belongs to another `nihilo.board`, as after a track was changed by hand, the note says that the copper was poured
anew: nothing else moves, and it may differ a little from that of boards which are made already. Keep both files in your version control.

It also says so where nothing has changed and a newer version of Nihilo finds something wrong with the kept board. Then it is not touched:
somebody may have ordered it. Delete the file to have another one.

### F040 - The package is not what was verified

`nihilo deploy` found no package, a file that differs from the manifest, a source that was
changed after the package was made, or packages of parts that are not those in `nihilo.lock`
any more. Run `nihilo fab` again.

It also names files that somebody has added. One of a kind that factories take, in
`electronics`, `firmware` or `mechanics`, is an error, any other a warning; results of the test
station in `test` are neither. Move them out of `build/fab`: `nihilo fab`
does not throw away what it has not made.

`nihilo fab` says it when the source changed under its hands: some stages have seen the old
one and some the new one. As a note it tells that a run made no package and that `build/fab`
still holds an earlier one, or that the board can be ordered and its test is still missing: after
`nihilo fab --test-later` it is not worked out until the next `nihilo fab`.

`nihilo fab` writes the package as soon as the board has passed everything, and adds the test of
finished boards when it is worked out, which can take longer than all the rest. Whoever interrupts it
meanwhile has a package without `test/`: the board can be ordered, and the same command goes on
where it was. `nihilo deploy` warns of it.

### M001 - The enclosure cannot be made as described

The message names the place, the help says what to change and by how much. The reasons:

- `wall`, `gap`, `above`, `below` or `corner` in `enclosure` leave too little for the printer
  or for what stands there.
- The lid is too low for a screw of a usual length to hold in it, or for the opening of a
  plug: `above` raises it. Or the floor is too thin for the heads of the screws.
- The holes of the board are for two kinds of screw, or so close to each other that the heads
  do not fit side by side.
- A part that nobody plugs into or presses reaches through a wall, such as the antenna of a module: `gap` makes room inside,
  `stands-out` allows it.
- An opening would cut through a screw post, break the edge or a corner of the case, or leave
  less than 0.8 mm to the next one.
- Walls, screws and other openings would hide more than half of a light, a vent or a sound hole.
- A plug sits more than 8 mm deep in the case, comes in at a slant, or would hit the board or
  another part before it reaches its socket.
- Two sockets stand so close together that their plugs, grips included, do not fit side by side.
- A button lies so close to a tall part, a screw or a wall that the collar of its plunger has
  no room, or the hole over it is too narrow for a plunger. Or its package puts the button lower
  than the body around it.
- The shaft of a knob ends inside the case, where nobody can turn it: a longer one, or a lower case. The help names the part that makes it high.
- A part stands where the case needs a screw post, the ring around a screw head or a wall.
- A `text` or a `magnet` runs into an opening, a screw or the edge, the letters are smaller than a printer can make them (4.8 mm), or the magnet
  reaches into a part or the board: `below` or `above` makes room.
- `beside` a part there is no room for its `text`.
- `feet` find no room in a corner of the floor, are wider than a printer spans (9.5 mm), or the floor is too thin for their seats.
- Something looks out of the side that the case `stands` on, or its openings leave too little of the slot; the help names the free
  sides. `stands` goes neither with `feet` nor with `ears`.
- A `door` runs into a wall, a screw or an opening, is narrower than its own tabs, or its screws reach the board or a part: `below` or
  `above` makes room.
- `ears` have a hole that no usual screw fits, find no room between the corners, or lie where a plug goes in:
  lower the floor with `below`, or name other sides.
- What is left of a wall between all this would be thinner than 0.8 mm, hang in the air while it
  is printed, or touch the rest in a line only.

### M002 - The test jig cannot be made

The package is written all the same, without a jig, and says so: in the words of `fab`, in `order.md` and in
`test/jig.md`, which then tells how the contacts are held by hand. A single contact that is in the way costs no
jig: its net gets another place, or is not touched, which Q008 tells. `P1`, `P2` and so on are the spring contacts of the test plan; the
part named is the one whose pad a contact touches. The reasons:

- A contact would come up under a part or right beside it, over the edge of the board, or
  where the board rests around a screw, or its receptacle would hide a light.
- Two contacts are less than 2.4 mm apart: their receptacles do not fit side by side.
- A part or its leads reach so far out of the board that there is no room for the receptacle
  beside them.
- There are fewer than three places, far enough apart, where nothing stands on either side,
  so that the jig can hold the board from below and above, and the board would tilt.
- The board would go into the jig turned or upside down as well. Pins go through its screw
  holes, so one hole that is 2 mm off the pattern is enough.
- Two screw holes are so close to each other that the clamp has no wall between the pins.
- A plug comes in at a slant, or so close to a corner that a part of the jig is in its way.
- Beside a contact a wall would get too thin to be printed.

### M003 - A solid cannot be made as described

The message names the solid and the feature, `bracket/holes`. The reasons:

- A feature changes nothing. A cut lies outside of the material: its place is wrong, or its axis
  points away from it. Or a form that is added lies inside of what is there.
- A length is not above zero, an outline crosses itself or does not close, a feature has no place,
  or two have the same name.
- The edges to round or bevel are not found. They are named by the two sides that meet there:
  `plate.top` and `plate.side`. The help lists the sides that a feature has.
- A radius or a bevel is larger than what lies between the edge and the next one, or edges meet in
  a corner that has no shape yet: round them all in one feature.
- The solid falls into pieces, or two forms only touch. Let them reach into each other.
- The geometry program has no answer for exactly these surfaces, mostly where two nearly touch.
  Another tenth of a millimetre helps.

### M004 - A gear cannot turn

With these numbers a cycloidal gear cannot be put together, or not turned. The help gives the
nearest number that works. What usually
works: offset times number of rollers is 0.5 to 0.8 of the radius of their circle, rollers are four
times as thick as the offset or more, and the circle of the output pins lies halfway between
bearing and lobes. With two discs an odd number of lobes and an even number of output pins make both the
same part.

### M005 - A gear is too weak

At the `torque` of a gear the rollers or the output pins press so hard on the discs that the material
is near its limit, which it reaches at the number of times that the message tells. An error means that it
gives way at the torque itself. The pressure is that of a line contact after Hertz, which yields below the
surface at 1.67 times the strength of the material. Play counts: with 0.1 mm of it only the few
rollers that are reached first carry.

### M006 - A maker would send the solid back

Measured on the finished solid and held against what makers publish: JLC3DP for what is
`printed` (PA12 in powder, the others from filament), JLCCNC for what is `milled`
or made from a `sheet`.

- It is larger than the machine.
- A wall is thinner than a part of this size needs: for prints 1 to 2.5 mm, for metal 0.8 mm (an
  error below 0.5), for milled plastic 1.5 mm (below 1). A print with less than three tenths of that is an error as well unless it is one flat sheet (an estimate:
  no maker names a floor). `thin NAME 0.6mm` allows less beside a feature, `thin file 0.6mm` in a solid from a file. There
  a wall is what is thin below a whole disc of 6 mm (an estimate): lips, creases and splinters of free forms are none and are not told.
- Milled: no tool reaches a face along x, y or z, from either end. Or two walls meet in a sharp inner corner,
  and an end mill is round: a corner so deep needs a tenth of its depth plus 0.5 mm as radius.
- Printed from filament: something hangs over and needs supports, which leave marks. A note, because it can be
  meant; one for all if there are more than three such solids, with the worst of them, and `nihilo solids` has the rest. It speaks of the solid
  as it is drawn; `nihilo solids` also writes `print.md`, which says how it lies better.
- The side that `down` puts on the bed leaves no room in the printer, or the material is no filament. Said when `nihilo solids` or `fab` lays the pieces.

- From a sheet, which is as thick as t: it is thinner than 0.5 mm or thicker than 6; a bend is tighter than t, or than 3 t for 6061,
  which cracks; a flange is shorter than 3 t; a hole is narrower than t, nearer than 1.5 t to an edge or than 2 t to a bend; a cut
  goes only half through, along the sheet or shapes its edge. As errors: a form is no part of
  the sheet, or two flanges need the same place, bent or while the sheet is flat.

The place is given in the axes of the solid.

### M007 - A solid does not hold its load

Computed with finite elements at every `load` of the solid, and in finer cells around the three places where the
material is used most.

- It holds less than twice a load, as a warning, or less than the load itself, as an error. The stress is that of von
  Mises, or what pulls the layers of a print apart; the message says which, and where.
- A note says that the stress is not certain, if finer cells still change it by more than a fifth and it
  holds less than six times the load. In a sharp inner corner
  that is always so: round it.
- There is a `load` and no `hold`, no material, or the side that is meant was cut away.
- As a warning: it is of TPU. Rubber stretches by half before it carries much, and all of this is reckoned for small strains.

Nearer to a held side than one cell (about a fourteenth of the edge of a cube with the same volume) nobody looks:
a real screw or clamp gives way a little there, `hold` does not.

### M008 - Screws do not hold a load

A solid is held `with` screws, and they hold less than twice one of its loads, as a warning, or less than the load, as
an error. A force is shared evenly by all of a group, and a moment by how far each is from their middle. The message says what gives way:
the screw, the thread that it is turned into, or the wall of its hole. What presses on a screw counts as if it pulled, because nobody has
said on which side the other part lies.

As a warning also when nothing can be said: one screw alone lets the solid turn and a single row lets it tip, unless the load goes through
their middle; the feature is no round hole, or the screw does not go through it.

### M009 - A part does not get to its place

In a step of an `assembly` a part would stand in another one, or something is in its way there. The message says which two, and how deep they are
in one another along the way it comes. Up to 0.03 mm count as touching. Put it `at` another place, make room, change the order of the steps, or
say from which side it comes: `from x`, `from back z`. A part that is meant to be larger than its seat is `pressed 0.02mm`; the hint names a
number with which it goes, up to 0.5 mm, if there is one. Pieces of the device are not held against one another: `solids` says from where to
where each of them reaches. `check` looks at the board and at the parts that a `place` fixes, `at` a point or an edge; the case and the other
parts follow with the layout. So does M010.

A board on a link with a skin is held against the solids there too. If one of them only stands for the board, the unit says `stand-in Board`; that has to be `bought`, in the body of that link, and
where the board is, up to 1 mm (an estimate). As a warning: parts of the board reach farther than that beyond the box around the solid, and whether the board gets to its place was looked at
with the solid. A solid that holds a board, `held by Cradle`, has to be in the body of that link as well.

Lines about half a millimetre apart look for that, and closer ones for small parts: a corner that is thinner may slip through. Ways are straight,
or straight and then one turn about one line: `put Lid swung y -8deg over -30mm 0mm 25mm` for a lid whose foot goes under a lip. While it turns,
it is looked at each time that its farthest corner has gone a millimetre, and may be deep in nothing; the message says how deep it was at most. A
point of the line that lies above the seam also moves the foot back while the front is up. Of what is `tilted` in on any other way only the place
where it ends is looked at.

### M010 - Screws do not fit

In a step of an `assembly` the screws meet something before their heads sit, find no thread, cut into the part that they should pull, do not fit
with their heads, or cannot be reached: the screw needs its own length above its hole, and its key the length of the short arm (ISO 2936). As a warning
they sit less deep than a thin nut is high (0.55 of their width, for plastic 1.5), or pull across a gap at what rests on nothing.

As a warning too, the thread is in a solid of TPU, which is rubber: the screws pull out.

A thread is where a hole is narrower than the screw and as wide as its core at least: 3.3 mm for M4. In a nut or an insert that
means the bore of the solid that stands for it.

### M011 - Nothing holds a part

At the end of an `assembly` a part can leave the way it came: no screw goes through it and nothing stands before it. Add `screws`, or say that it is
`glued` or `pressed`. The part that was there first is not asked, and nobody looks at the other directions.

### M012 - A sounder is far from its holes

Between a sounder and the lid is so much air that the way sideways into the case is wider than the opening of the sounder itself: a
ring as wide as the opening has more surface than the opening once it is higher than a quarter of the width. What goes there does not
come out of the holes. How many decibels that costs depends on the whole cavity, and nobody computes it. A ring of foam or a tube from
the sounder to the lid keeps the sound together; it is not seen here, so the note stays.

### M013 - Metal lies close to bare contacts

In an `assembly` a solid of metal, something bought whose `material` nobody names, or a screw lies less than 1 mm before contacts of different nets on the board, with nothing
between them. Solder stands up, prints warp and screws pull a plate crooked: whoever touches both makes a short. Leave more air, or put a sheet of
plastic between, as a `solid` of its own or as the case. The millimetre is an estimate. Looked at are the pads of the board, straight up
from them, and the ends of leads; not the metal caps of the parts, which stand higher, nor whether paint or anodising would insulate.

### M014 - A hole that is not through

`through` in a `solid` goes as far as the form that the hole begins in, and here it does not come out: behind its end stands more of the solid, or
it begins below something. No screw gets in. The hint has the depth that goes through all of it. If the hole is meant to end there,
write that `depth` instead of `through`. Asked is what is left at the end, with all cuts that follow.

### M015 - Nobody says where screws go

A solid has a hole whose name begins with `screw` or `bolt`, or a part of the device brings screws along as an `accessory` with their size, or as
something `bought`, and no `assembly` puts the solid anywhere. So nobody has looked whether they reach a thread, are too long or cannot be turned: write
the `assembly`. Not said of holes of which `hold .. with` says what sits in them, of holes that a motor brings along, and of a solid
that an `assembly` has; there `M010` and `M011` speak.

### M016 - A file of a solid cannot be used

`solid Trunk { file "skins/trunk.stl" in mm }` takes its form from a file: STL, whose unit the source has to say, or STEP, which brings its own. It is an
error if it cannot be read, has a gap or an edge at which more than two triangles meet, is inside out or runs through itself, or is
smaller than 2 mm or larger than 2 m, which says that the unit is wrong. The place of the first gap stands beside it. Whatever drew the file can
usually close and turn it; in a program for meshes it is called "make manifold" or "repair".

`hole feet 3.4mm from back z at ..` beside `file` names a hole that the file has. If there is material in it, or no wall around it, that is an error as well: `at`
is where the hole begins, in the axes of the file.

What is in a file is taken as it is: other holes, roundings and loads on it are refused, and so is a STEP file of free forms that this reader does not
finish, for which STL is the way. A solid of triangles is not written as STEP. As a note: seams of the file were closed.

### M017 - Something sticks out of the skin

`skin Front Back shows Horn` in an `assembly` says that all the rest lies behind `Front` and `Back`, except `Horn`. The finding has the
part, how many millimetres it lies beyond the skin where it does most, and the place in the axes of the assembly. Where the
skin is open wider than `openings` and that is why something behind it can be seen, one finding names the openings, each with its middle and the
widest ball that fits through, and what lies behind them. A place counts as behind the skin if more than half of all ways from it end at the skin. Boards that a `machine` mounts on
a link with such a body are looked at too, with those of their parts of which the source of the board says where they stand (`at`, `edge .. at`). What
somebody presses, sees or plugs in may look out.

In a `machine` the skin of one link may cover what belongs to the next. What the skin of its own link leaves bare is therefore looked at with the skins
of all links on: with every joint at 0, where what stays bare is an error, and with each joint alone at both ends of its `range` (one without ends
at -90, 90 and 180 degrees), where it is a warning with the joint and the angle, each part once, where it looks out most. Two joints that
are both turned are not looked at, nor the angles in between. The cells are those of the whole machine then, up to 2 mm wide.

Outside is where a ball as wide as `openings` can roll to, 50 mm if nothing is said: what lies behind a wider opening counts as outside. It is
computed in cells of a 150th of the skin's length, at least 0.4 and at most 2 mm; less than one cell or 1 mm is not told. That a part lies in
the wall says `M009`. Screws and cables are not looked at.

### M018 - Something needs an opening in the skin

Behind the skin of an assembly is a plug, a button, a window, a lamp, a sensor for air or something that sounds, and on the straight way out from it stands
the skin or something else. The finding has the size of the opening that its package asks for, where it begins and where it goes. `nihilo solids` writes
`ASSEMBLY-openings.stl` with all of these ways as closed bodies: subtract it from the skin in the program that drew it. Of a lamp's opening
80 % have to be free, of one for air or sound, which may be a pattern of holes, 20 % (both are estimates), of the others all.

Sockets of the cables of a `machine` need none. What else nobody needs from outside stands behind `hides`: `skin Front Back hides hub/led hub/log`, or a
whole board, `hides hub`. As a warning: the source of the board does not say where the part stands, so its opening can be drawn nowhere. Not looked
at: whether a finger or a plug gets as deep as the part lies.

### M019 - No assembly has the device in it

A note. `limits` and the report speak of the device as it is delivered. With `put Lamp`, or `put Lamp.board`, `Lamp.base` and the like in an
`assembly`, size and weight are those of the whole. Without it the size is that of the device alone, and the weight is that of the device and of
all assemblies: a solid that stands for the board or for a part of it, `solid Board { bought "the assembled board" 10g }`, counts twice; with `0g` it does not.
If the assembly is a thing of its own, nothing has to be done.

### M020 - Words that a table does not have

`nihilo solids --words words.zh.csv` writes the page of the steps in another language as well, `steps.zh.html`. The table has three fields in each line, a sentence or a name in English,
what it is in that language, and the first step that says it, which may be left out; `build/solids/words.csv` has all that this device needs, with what is translated already. For a machine it writes the labels and the wiring of its boards as well, and `nihilo fab --words` puts all of them into the package of the machine; that of a single device has none in another language. A warning counts what has no translation and stays English on that page, names the first eight and says where each is said first.
`nihilo view` and `nihilo dev` take a `words.zh.csv` beside `nihilo.toml` by themselves, or the one that `--words` names, and put the same kind of table on the page that people play with, with all that it needs in `build/words.csv`: the
names of the device, its parts and its scenarios, and what the knobs do. The page is in Chinese or English, or in the language of the table, whichever
the browser asks for first. Where a sentence about a knob has no translation the page leaves it out and shows the general name alone; a name stays as it is in the source.
An error: a line has too few or too many fields, or a translation leaves out something in braces, such as `{n}`, where a number or a name is put.

### M021 - A solid of its own link stands in the picture of a camera

Its housing, the skin of a head, an ear: from the glass 48 x 32 straight lines are drawn through all of the picture, and what they meet of the
link that carries the camera is told, with its share of the picture, the side at which it is and how close it comes. A note, for
a camera on a hand is to see its fingers; a warning when more than half of the picture is closed. Other links, which move, are not judged, nor
a link that is only a `box`, nor the boards. A camera on a cable stands where its device does, which must have nothing else in it.

### M022 - An opening cannot have this size

`opens rgb 8mm` in `enclosure` gives the opening above one part another size. It is refused where the package has no `opening` upwards or
several, for the socket of a plug, whose size is that of the plug, for a round one with two numbers, and where it would be smaller than the
package says: a display would lose its edge, a button would stick. One line for each part is enough.

### P001 - Too hot

A part or the board gets hotter than its limit in the warmest room that `ambient` in
`limits` allows, with every part turning as much power into heat as in the hottest run, on
average. As a warning: it would with a rise that is a quarter larger, and the estimate can be
that wrong; or it would if the worst second of a scenario lasted, and then it says after how many
seconds that is too hot. If it can last, like an alarm
that sounds until somebody comes, write a scenario in which it does. If a scenario happens once in a while only, such as a fall or a crash, say
how often at most, and why: `once in 10min "somebody has to lift it first"`. Its heat is spread over that time then, and what gets too hot while
it lasts is an error all the same.

A part that states no `junction` has the limit `ambient`. Of a resistor, a capacitor, a coil and a connector that is the temperature of the part
itself, with its own heat. Of every other part it is that of the air around it: the message tells how hot it gets there by the heat of all the
others, and P015 what its own does.

Parts that heat themselves want more copper around their pads, less power, or a larger
package. Parts that heat nothing are warmed by their neighbours or by the air in the
enclosure.

More than three parts that something else heats are told as one finding: whom it hurts most, and where
the heat comes from. All of them stand in `parts` of the JSON.

### P002 - A supply loses too much voltage

Copper between the source of a supply and a pin takes so much voltage that the pin gets less
than its `operating` range asks for, or more than a tenth of the supply (a warning: 3 %, or a
pin that gets too little only when the regulator makes the least that it promises). What
ground loses counts too, and one second in which it happens is enough. Tracks need to be wider
or shorter, or the net needs an area of copper. "No copper connects" means what it says: the
layout is unfinished.

### P003 - Copper carries too much current

The current per width of copper is so large that a track as dense gets more than 30 K
warmer than the board around it (a warning: 10 K, or 30 K if the worst second of a scenario
lasted). It is an error, too, if the worst second alone warms it by 30 K, as when a blocked motor
draws its current through a thin track. Other copper that cools the track is counted, and so is that a
short neck gives its heat to what is wide at its ends. Make the narrowest part of the net's
tracks wider or order thicker copper (`copper 70um`).

Beyond some 300 C the message says after how long the track burns off: the laminate under it goes, and
the copper right after it.

It may also be one via, named with its place: the wall of its hole is copper 18 um thick. It is short,
and the copper at both ends cools it, so a hole of 0.3 mm bears 7 to 10 A before it is 10 K warmer than
that copper. Put several beside each other where the current meets them at once; behind each other the
first one takes most of it.

This holds for signals, too: what a transistor switches is laid as thin as any signal if nobody says
what it carries. With `net SW amps 5A` it gets the copper for that, whether the source knows a voltage of
it or not. Where no run tells through which of several pins the current goes, it is a warning at most.

### P004 - An edge is too slow or a level too weak

A signal takes longer from low to high or back than its standard allows; there is one for
I2C, by the clock of the bus. Or it does not reach a level that all of its receivers
understand. As a warning: more than 80 % of the time, or less than a tenth of the supply
between level and threshold, the reserve that I2C asks for against noise. Slow I2C lines need
smaller pull-ups or less capacitance. Weak levels come from a load that is too strong for the
driver, as a small pull-up is for a line that has to get low, or from parts with different
supplies on one net. The message names the receiver that asks for most, the help the driver
that can do least; whether the two ever talk to each other is not looked at. A level is where a net stays, and where it turns while it swings is none (P018). One that moves
slowly through what no input can tell apart, as the light of a disc that turns, has its levels before and after; whether
an input was in doubt meanwhile and came back is `S006`. While the supplies are still on their way nothing counts as a level, and a side
that no run has shown, such as the high one of a line that stays low, is not judged.

### P005 - Radiates too much

The estimate for this net lies above the limit for homes: 40 dBuV/m at 3 m below 230 MHz (a
warning), or more than 20 dB above it (an error). It is an early hint and no measurement:
the estimate is an upper one, and the device may pass although it is above. Shorten the
track, keep unbroken ground below it on its whole way, slow the edges with a resistor of 22
to 100 ohms at the driver, or filter signals that leave the board.

### P006 - The enclosure goes soft

At the highest `ambient` of `limits` the air inside is as hot as the plastic can stand (an
error), or less than 10 K cooler (a warning). A case in that state sags, and its screws lose
their hold. Print it from another plastic: PLA gives way at 57 C, PETG at 69, ABS at 87, ASA at
100. Sun on a dark case makes it hotter than any of this says.

### P007 - A sensor feels its own device

What the device itself gives off makes a sensor for the temperature around it more than 1 K
warmer than the room, at the `ambient` and the heat of `P001`. It reads as much too high, and one
for humidity too low: by some 6 % of its value per kelvin. No scenario shows it, for in a run every
part is as warm as the room. Make less heat: an alarm that sounds in bursts, a dimmer display, a
processor that sleeps. Keep the sensor far from what gets warm and close to the openings of the
enclosure, leave no copper below it on either side of the board, and cut slots around it. What is
left the firmware can take off, by as much as a finished device reads too high beside a good
thermometer after an hour.

`nihilo fab --draft` tells it for each scenario by itself, before anything is judged: `warmth  env reads too high .. left-alone 4.0 K`. Whoever
wrote the scenarios knows which of them is an ordinary day. They are played as fast as for a page; those of more than 60 s and those that are
`seldom` are left out, and the air stands still.

A thermometer that is there for the heat of a part, such as the one of a heated bed or of a transistor, is told by
`place SENSOR feels PART`. Then nothing is said, as long as that part gives off heat in some scenario.

### P008 - Copper falsifies a measured current

An amplifier takes the voltage of a shunt at a place that the measured current has yet to pass,
or has already passed. Every millimetre of 35 um copper, 3 mm wide, adds 0.17 milliohm: a sixth of a
shunt of one milliohm, and four tenths of a percent for each kelvin that the copper gets warmer.
More than 1 % of the current is a warning, more than 10 % an error. Take the voltage at the inner
edges of the two pads, between them, with a thin track for each side that carries nothing else,
and lay both tracks beside each other to the amplifier. Where one side is ground, its tap must not
simply go into the ground area: give the amplifier's negative input its own track to the pad.

### P009 - A transistor gets too many volts when it turns off

The current of a power stage jumps from one switch to the other within nanoseconds. The loop from
the capacitors through both switches and back has an inductance, some 1 to 10 nanohenries, and
answers with volts that come on top of the supply: 20 A that stop within 5 ns in 5 nH make 20 V. It
is an error if the loop alone is too long, a warning if it is too much together with our estimate of
where the current runs inside the parts.

Put ceramic capacitors right beside the two switches, on the same side, and lay ground without a gap
into the layer right below, with several vias at both ends: on four layers a loop has a third of the
inductance that it has on two. A larger resistor at the gate turns the transistor off more slowly
and warms it more. A transistor for more volts is the last resort.

The warning that no capacitor lies beside a stage means that none is connected between its supply
and its ground at all, or that no copper leads there.

### P010 - A heat sink does not lie flat

Parts, or the leads of parts on the other side, stand in the area that `heatsink` claims for itself.
It touches them and not the board, and the temperatures of this report are then far too low. Place
them on the other side or beside it, or state the smaller area that really touches. Behind a `gap` only a
part that is higher than it does so.

### P011 - Copper too close for the voltage

Between two nets with more than 30 V between them copper has to keep more distance than a factory
asks for, or dirt and moisture make a path for a current. An error lies below
IPC-2221B for a voltage that surely occurred in a scenario: from 31 to 100 V 0.13 mm under the solder
mask, 0.1 mm inside the board, 0.4 or 0.5 mm between pads of two parts. A warning lies below 0.3 mm
under the mask and 0.65 mm between pads, or takes the voltage that the extremes of both nets allow:
a boot supply that rides on its switch looks like more volts than it has. Each error stands for itself; warnings are
one, about the worst pair, and `data.others` has the rest.

Move the parts or tracks apart, or raise `clearance` in `rules` for the whole board. Pads of the same
part are as its maker made them and do not count, nor does a track within 0.25 mm of its own pin that is no closer to the next pin than
the two pins are to each other. This is no judgement on mains voltage or on
insulation that protects people: other standards ask for ten times as much there.

### P012 - A contact carries more than it is made for

What the runs send through a pin of a connector, or out of a supply that a chip makes for others, such as the 3.3 V of a USB bridge,
against its `max`; `sim` says it as well as `fab`. An error if it is more over a
whole scenario, or in one second more than the `peak-amps` of the part; a warning if a second had
more than `max`, for nobody can tell whether it lasts. A contact that gets hot loses its spring, gets
worse contact and hotter still. Take a larger connector, or share the current among several contacts.

Where the source does not say which connector a cable of the `harness` is plugged into, its current
is taken to divide equally, and the finding is a warning: write `lamp.PLUS -- out.P1`, not the net.

### P013 - The current a net is made for never flowed

The source states a current for the net (`net MOTOR 24V amps 10A`), and no scenario brings half of it.
What `fab` says of heat, lost volts and copper follows from the currents of the runs, so it holds for the
small load only: ten amperes heat copper four times as much as five. Write a scenario in which
the load is as large as it may get, two seconds long or more. The width of copper is laid out for the
stated current either way. What leaves by a cable counts as far as the board measures it, with a shunt or a switch
of its own; a chip in between whose model does not say what it passes on shows nothing, and then this says too little.

### P014 - A supply comes onto the board at no contact

A supply in `harness` hangs on a net that no connector of the board leads to, and brings more than a track
of the usual width carries. Copper is judged between the place where a current comes in and the parts that
take it. Here the first is unknown, so the net gets no wider copper for what the scenarios have shown,
and nobody has looked at its heat and lost volts. Write how it is on the finished device: `supply.P --
power.PLUS` instead of `supply.P -- VIN`. Then the fuse and the switch in between carry the current, too.

### P015 - Nobody has judged whether this part bears its own heat

Its package names the air that the part bears, `ambient`, and no limit for its inside. By the heat of others it stays within that, but its own makes
it hotter inside than that air may be. The coil of a relay may be: that of a GRK gets 140 C in air of 85 C, and its maker has counted
it. A chip in a small case may not. Look into its datasheet for the largest temperature of the chip or the winding, or for the class of its
insulation (B is 130 C, F is 155 C), and write `rating { junction ..150C }` into the package: P001 judges by that from then on.

### P016 - Only its wind saves this board

A scenario says that air goes along the board, `air 5m/s`, and with that air nothing gets too hot. Without it something would, under the same load: the message
says what comes first, how warm it would get and how long that takes after the air has stopped. So long the program has to
notice that the fan is stuck, the inlet is covered or a wire is off. No scenario shows that it does. Write one in which the air stops under
the full load, `at 1s air 0m/s`, with what the board can feel of it: the thermometer that gets warmer, the current of
the fan, its speed. If the program switches off in time this warning goes, and if it does not P001 says so.

### P017 - How hot this diode gets was not judged

A converter that switches one half itself has the other in a diode beside it. `fab` computes such a converter by the mean of its pulses, and a
diode on the board has its share of the current and its heat from that as well, also behind a resistor of up to 1 ohm that measures. Two are not found
(docs/LIMITS.md, "A step-down converter whose diode is a part of its own"): a transistor whose body diode does this work where there is no
other, and a diode of which a pin comes off in a scenario with `cut`, for as long as such scenarios are played. The chip stands for it there: its current and its heat are
counted in the chip or nowhere. A diode behind more than 1 ohm would be a third, but `check` takes that for none at all (C074).

Instead of the transistor take a Schottky diode, which also loses less. Or let `nihilo sim --exact --json NAME` compute every pulse of a scenario: under
`parts` it says how many watts the part takes; multiply that by its `theta-ja`. Until then give it copper and room, and take one for more than it needs.

### P018 - A line swings before it comes to rest

What switched a line was one change, and the line went through both levels of an input three times or more: the inductance of a cable or a coil and the
capacitance of the line pass their energy to and fro until the resistance in their way has eaten it. An input that is read now and then sees none of it. One that
counts edges or wakes up at them takes each. Put a resistor in the way of the current, close to what switches: the root of inductance over capacitance, in ohms, ends
it within one swing. Or, where a resistor is there, take so much more capacitance at the input that this root is below it. The voltages at which the line turned count as
no levels for P004.

It is said where the swinging stops: a line that goes on like that is a clock. Where a run was not asked for fine steps (`nihilo sim`) the
simulator may step over swings of a net that nothing holds; `fab` plays them.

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
the board is refused, because its nets would be wrong. A layer inside that joins nothing may be a plane whose file shows
what is cut out of it, and does not say so. Without the solder mask the pads are taken
from the copper, without the outline the size is a guess, without the silkscreen directions cannot
be checked: the message says what it costs.

### D005 - Layers inside of the board are missing

The names or attributes of the files count more layers of copper than are there, or a hole ends at a layer that
nothing names. The list of nets without them would be wrong, so the board is refused: give the files of all
layers. Blind and buried holes are understood only from files with attributes (Gerber X2). A warning says that many
vias lead nowhere, which looks like a layer of which no file tells.

### D006 - A file cannot be read to its end

It is cut off, or holds something that the format does not have. Copper and holes have to be
complete; the message names the line. Get the file again from where it came.

### D007 - Holes that do not fit the copper

The holes should meet the pads. If the file does not state its unit or format, or counts from
another corner, that is found out and noted. If nothing makes them fit, the file belongs to another
board or to another version of this one. A hole without plating has to keep away from copper: where
it does not, a screw may join nets, and a track may be cut. Where two holes for screws overlap, one
is wrong. A layer inside of the board whose pads do not lie on the holes is mirrored or belongs to another board.

### D008 - An outline or hole that Nihilo cannot make

A board is a rectangle, a circle or made of straight lines and arcs, 200 corners at most. Holes for screws are
M2, M2.5 or M3; what is cut out is a circle, a slot or a rectangle with round corners, 1 mm wide or more. Whatever
else the old board has is named here and not in the source. A note says where a sharp inner corner became
as round as the cutter makes it. An inner corner without the room for that between its neighbours, such as a slant
of 0.1 mm across it, stays in the source as it was drawn and is named: C030 asks for a wider one. Several boards beside each other are refused: give the files of one.

### D009 - Copper and names of nets contradict each other

The files give names to pads, and the copper joins pads of different names, or does not join those
of one name; or a ground pin is cut off from the other grounds. The source follows the copper. Look
at the place on the old board: a layer may be damaged, or the old board has a mistake.

### D010 - A listed part has no pads

The list names a part, but where it should be there are no pads, or nothing says where that is
(D022). The list may belong to another version of the board. The part is missing in the source, and
its pads are there without a value (D011): give them the value by hand, or find the placement list.
What goes with another part and has no pads of its own, such as the socket `U3-1` of `U3`, is missing
too: name it in the package of that part as an `accessory`.

### D011 - Pads that are on no list

Parts soldered by hand are often on no list. Where the pads can only be those of one part of the
registry, that part is assumed. Other pads become a part of the project's own, so that no wire gets
lost; what it is has to be said in its package. If the list has a part with this designator that is
something else, the message says so: one of the two is wrong.

### D012 - A part that the registry does not know

It got a package of its own below `packages/`: the pads as they are on the board, the pins with the
names that the files give, and what the lists say about it. What the pins do, which voltages they
bear and what the part contains nobody can read off a board. Answer the questions in the package
from the data sheet, or replace it by a part of the registry; `nihilo add` without a name lists
what there is. A part with pads on both sides of the board, such as an edge connector, becomes two,
one for each side.

### D013 - Value, number and pads do not fit together

A part number stands for another value than the list says, for a part with other pads, or two lists
disagree. The number may be wrong, or the list may belong to another board.

### D014 - Direction or side of a part is not certain

The pads look the same after a turn, or from the other side of the board, and neither list nor
silkscreen decides. Compare the marked parts with the old board: a diode, a chip or a socket the
wrong way round does not work.

### D015 - The placement list and the pads disagree

Positions are matched with the pads whatever unit, corner and side the list counts from. If only
few match, the list belongs to another board. So does a bill of materials without places if the
board has not the designators or the pads of its parts; nothing is taken from it then. If a single
part is listed on the other side, the pads count.

### D016 - An assumption

Something that the files do not say was taken for granted: which net is the ground, which pads
belong together, that an image of firmware is meant for this board. The message says what. Pads
are taken for one part if they lie around its place on the list, are as many and as far apart as
the name of its footprint says, look alike, and are found around all parts with the same
footprint. Where that is not convincing it is a warning, and the package of the part asks. Gerber
files with X2 attributes name the part of every pad.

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
enough, and marked, because `O` and `0` are easily confused. A sign by itself, such as the `+` beside
a connector, is read from files of Nihilo only: in others it could be any line of a drawing.

A text on the solder side becomes `text ".." near` the part there that it stood by, or its pin if it is clearly beside
one pad: the layout chooses the exact place anew, and a note says so. If no part of the solder side is within 5 mm, the
source leaves the text out, and a warning names it: `text .. at` prints on the component side only.

### D021 - A board without pads

Pads are copper that the solder mask leaves open, and none was found. Either the layers of the mask
are wrong, or the board is all copper, like an antenna or a filter for microwaves: what such a board
does lies in the shape of its copper, which the source has no words for.

### D022 - A list does not say where its parts are

Without a placement list and without X2 attributes nothing says which pads belong to a part of the
bill of materials. It gets the pads beside its designator on the silkscreen if they are those of its
type, or as far apart as the name of its footprint says (`0603`, `P10.16mm`, `DIP-14`), and if no
other part could be meant. Parts of a type that fits on as many places as there are such parts need
no designator. A designator may stand nearer to a neighbour than to its own part: compare the values
with the old board before you build. All others are named by D010.

### D023 - Parts that stand where nobody wants them

A data sheet or a package wants a part near another one, such as a capacitor at its supply pin, and the old board has
it farther away. The source keeps the place, and `nihilo fab` refuses it (F001). Remove the `place` lines of the parts
that are named, and the compiler looks for better ones.

## Attacks

### R001 - An attack did more harm than it may

The device did not survive as well as it has to: most attacks may disturb it for a moment, but
it has to recover by itself, and nothing may be damaged. `nihilo redteam NAME` repeats a single
attack and shows its waves.

What is cheap, common and often deadly is made before everything else: a spark of 8 kV into each
contact, wires that slip to the contact beside, a supply the wrong way round. `nihilo redteam first`
makes only these, and `nihilo redteam --list` names all that can be asked for. It is no matter of seconds where scenarios are long: the
undisturbed device plays each of them once to find the one that sees most, and a short between a serial line and the ground
beside it is judged after a whole scenario. `nihilo fab` makes them even when the board has errors of its own, such as copper that
gets too hot, so that whoever changes the board hears of all that has to change; the other attacks
wait until the board has none.

### R002 - A spark destroys something

A contact discharge of 4 or 8 kV into a contact of a connector (IEC 61000-4-2: 150 pF behind
330 ohm) drives more current or more charge through the protection of a pin than the pin is
rated for: `esd-hbm` volts across 1500 ohm, and the charge of 100 pF at that voltage; 2 kV
where the datasheet says nothing. Or it exceeds the `absolute` voltage of a pin without
protection, as one that may go far below ground, or the `gate` rating of a transistor, or the `esd-contact` rating of a part that is there to take it, or `esd-bus` of a transceiver whose wires bear it
themselves. A TVS diode from
the contact to ground, right at the connector, takes the spark: `diode/esd5z5v0` for signals, `diode/esd5z12` for those in one plug with 12 V, as CC1 and CC2 of USB-C,
`diode/smf5v0a` or one of `diode/tvs` for supplies, whose capacitance would be too much for a signal. A series
resistor behind it keeps the rest away from the chip. `data.value` and `data.limit` are the
two numbers.

An output for a motor or a valve has diodes of its own, to ground and to its supply, and a spark finds its way through them, whatever the
`absolute` volts of the table. It is judged like a protected pin, by the current and the charge in these diodes, less what the load
sends through them anyhow. A resistor would be in the way of the motor: between the screw and the output belongs a ferrite bead or a
coil that carries the current of the load, such as `inductor/ilhb1206`, beside the clamp at the screw.

### R003 - An attack drives something beyond its rating

As S003, but only while somebody does what connectors allow: a contact on ground or on a
supply, a foreign or reversed supply, a hot day. The message names what is overloaded, by how
much, whose limit it is, and what helps. An event of less than a second gives its heat and its
average current over a whole one, because parts need time to get hot; a state in which the
device is used, such as the hottest day, counts as if it lasted.

A signal with nothing but resistors on its net may be beyond its volts for an instant, as when the zero of an electronic fuse jumps to
-24 V with a reversed supply and the pins behind 10 kohm follow 0.1 us later. That is no damage if the resistors let no more current and
no more charge through than the `esd-hbm` that the package names. A part whose package names none is not spared.

A cable that is plugged in with the voltage already on it swings against ceramic capacitors, up to
twice the supply. The cable is taken for 1 uH, an estimate. From 12 V on this counts as damage. At 5 V
it is a warning: it lasts microseconds, no datasheet says what that does, and many boards are
built that way.

A regulator may only be the victim: a load that takes its current at any voltage can hold a supply down
that comes back from 0 V, and the regulator then turns all it can give into heat. Then the finding says
where the supply has hung since, and the advice is about the load.

### R004 - The device does not find back to work

The attack is over, and after more than 10 seconds the device did not keep the promises of the
scenario that is named; before the attack it kept them at any time, again and again, and
whatever other scenarios had done to it. `data.symptoms` tells in what
state it is: supplies that are missing, bus lines that stay low, whether the firmware runs.
`data.power_cut_helps` tells whether it works again once its supply was gone for 2 seconds.
In the field somebody has to go there.

A promise that holds only because the scenario begins at a certain moment is not among them, nor is a greeting that comes once after power-up:
`nihilo redteam` names those of the scenario that judges, `after_power_up` in `--json`. `expect term never "good" to 9s` of a device that
says so every 30 s by itself holds after power-up, and is judged there only: what the device says while nothing happens to it is listened to once,
for as long as the scenario takes, at least a minute and at most five, or less if that takes too much computing (`R031`).

A button, a text that the device understands or a sensor may put it into another mode on
purpose: an alarm that sounds until somebody presses the button, a lamp that stays on. Redteam
knows of a mode only from scenarios. Write one that presses the button, sends the text or moves
the sensor, and that promises what comes of it and what ends it: then its presses and texts are
used to get the device back, and this finding stays away unless it is really stuck.

A knob that turns without an end, `turned` of `switch/ec11e`, has no mark: a timer that starts again counts from where the knob stands in that
moment, and a scenario that then sets `turned 2` begins elsewhere than the first time. So after an attack that took a supply away or made a
watchdog bite, or during which the scenario turned the knob, the promises are asked for once more with the knob begun from where it has been, and
from every other detent as far off as the scenario turns it. A device that keeps them from one of these places works, and somebody only has
to set it anew; one that keeps them from none is stuck. A setting that is lost without any of these reasons is this finding as well. Where
the scenario turns the knob too far to try every place within a minute of its time, or turns more than one, the advice says so: let it begin by
turning the knob as far as the setting goes, and count from there.

### R005 - The device stumbles over something it must not notice

Pieces within their tolerance, weather within `limits { ambient .. }`, a supply within what
USB or the supply allows, a contact that bounces as long as its package says, a sensor at the
end of its range: all this is everyday life, and a promise was broken meanwhile. The message
has what was expected and what was seen.

`clock wrap` lets `hal_millis()` begin anew at 0 in the middle of the scenario, as it does 49.7 days after the start, and `hal_micros()` with it, which does it every
72 minutes. `now - since >= 500` is right across that moment, `now >= next` is not: it is always true shortly before, and then false for as long as it ran ahead.
`nihilo sim --wrap 1.5` shows it.

`played from 14.3s on` tells when the scenario began that broke it, counted from the first moment of the supply. An attack
plays a scenario again and again, so it meets the device and the parts of the harness in any phase of what they do,
where `nihilo sim` always meets them in the same. The seconds in a promise count from there. A scenario has to hold
from any phase: one that only does if a neighbour happens to be silent has to say what makes it silent.
A device of other pieces (`tolerance`, and stimuli that say `differs`) is another device and none to which something happens: for it each
scenario begins as `nihilo sim` plays it, before anything has a charge.

Where many pieces differ at once, the help names those that are enough for it, unless it takes
more than three. Times that the firmware counts are as wrong as the oscillator of its chip, for
the CH32V003 up to 1.3 s in a minute: let the scenario look that much earlier and later.

What a device does on purpose when its sensor reads far more than usual is no failure. Write a
scenario that sets the sensor so far and tells what comes of it: promises that break there do
not count in the attacks on this sensor. One kind counts all the same: the voltage of a net that
the source declares as a supply (`net VOUT 5V`) has to hold whatever a sensor reads. If the
device may switch that output off, as an emergency stop does with the supply of a motor, let the scenario that does so
say it, `expect volts VMOTOR ..1V from 200ms`: then it need not stay.

### R006 - An attack brings an input to a level nobody guarantees

As S006. The simulated chip took it well, another piece may not. A warning, whatever became
of the device. When a supply comes or goes, a pin with a capacitor passes the levels in between
once each way; that alone is not told.

### R007 - An attack could not be simulated

The simulator gave up, for the reason given, or the attack has nothing to take hold of: a part of the harness with
several outputs, none of which is a source whose voltage could be changed. The device has not
survived this attack; nobody knows. A frequent reason is a `stimulus` whose range is that of good
days: cells `3V..4.95V` cannot be taken out. Let it begin at 0 V. "This takes too long" where a supply is plugged in
under voltage comes of a converter that has only ceramic capacitors at its input: they and the cable make a circuit that
every pulse of the converter shakes. A capacitor with some loss beside them calms it, `capacitor/hybrid` for example; the
comment above `registry/model/converter` says what else that saves.

### R008 - Nobody can say whether the device works

After an attack the device has to keep the promises of its own scenarios again. Here no
scenario promises anything that a dead device, or one whose firmware stands still, would fail
to do when it begins while the device is at work: there is none, or it only holds right after
power-up. A button that switches on and off by turns is no obstacle: the presses and texts of the
scenario are repeated behind it to get the device back, in their order, the other way round, and each twice in a row. Where on and off are two buttons or two
texts, let the scenario use both. Write one about what the device does all the time: what it says, shows, switches.
Until then the attacks tell what is damaged and nothing else, and none counts as survived.

`redteam` and `fab` say which scenario they judge by. The word `judge` in a scenario makes it that
one. Without it, it is the one that is about most things, of those the shortest: a net, a terminal, a display, a
part whose current is promised counts once, however many promises there are about it, and so do each terminal that is
written to and each button that is pressed. Twenty answers to twenty texts on one terminal are therefore one thing.
A promise that a dead device keeps as well (`volts q.G ..1V`, `current d1 ..1uA`) counts for nothing there. A
scenario that would come first with these promises is named together with them.

A part that takes a quarter of a watt or more in some scenario, and there four times what it ever takes in the
one that judges, such as a heater that nobody switches on in it, is looked at too: the attacks that speak for their kind
are made once more while it is at work (`power-loss power at rest until VIN is at 1.25V while heat takes 12W`),
and the scenario that switches it on tells whether the device is well again. Scenarios with several devices in a
row are left out of that.

### R009 - Contacts that were not struck

A spark into ground lifts the whole device above its surroundings, which a simulation of the
device alone cannot show. Contacts on nothing lead nowhere as long as the board isolates
them. Both are left to a measurement on the finished device.

Only parts of `class connector` are contacts for the attacks. Pads for wires, a holder of cells and a
board of others that the harness is wired to are named here instead, with their class: nothing was
tried there, neither a spark nor a wrong wire. Say `class connector` in the package if hands or
cables reach them. Cells of `class battery` are put in the wrong way round all the same.

### R010 - A part complains during an attack

As S002: the model of a part saw something its datasheet does not cover, for instance a
command that exists only because a glitch made it up. What the real part does then is not
known, so that the device came back in simulation is a hint and no proof.

### R011 - An attack makes the stack run into the data

As S005: stack and data together needed more RAM than there is. Usually a buffer grows with
what comes in from outside. Whatever the device did afterwards is luck.

### R012 - A promise is broken without any attack

At `clock wrap` it is a note about firmware that takes `hal_millis()` for the time since the start: with a clock that begins at 12.4 days
the promise is broken before the clock has begun anew, so that is not judged. A `static uint32_t next` that begins at 0 and is moved on by the period
does this. Let it begin at `hal_millis()`.

The scenario by which the attacks are judged fails on a device that nobody disturbs, as
`nihilo sim` shows as well. The attacks were judged by the other promises of the scenario
only, so nobody knows what they do to the one that is named. A note if the scenario does
something to the supply: that is left out here, since it would help a device that is stuck.

### R013 - The device overloads a part without any attack

As S003: it happens to a device that is only switched on and left alone. The verdict on an
attack does not count it, unless the attack makes it at least 10 % worse; otherwise every
attack would seem to be the reason. Mend it first.

### R014 - At the end of a range the device says something else

A sensor was moved to the end of its range, and a text did not come that the scenario promises;
the device said something else instead. A thermostat that says `ALARM` at 125 C and no longer
`OK` is right, one that says `sensor broken` is not, and no scenario tells which it is. A note:
no harm is counted. Write a scenario for this end of the range if it matters. The same is said of promises about
voltages, currents, edges and lamps that do not hold there: a wheel that turns too far because its disc has wider
slots is no harm to the device, but whoever wants 10 cm wants to know it.

The same is said when the supply is another one than in the scenario and a number changed with it:
a device that measures its battery is right to say `4.2 V` when that is what it gets. One whose
converter takes the supply for its reference is not, and may say the wrong pressure for the same
reason. Look which of the two it is.

### R015 - An attack makes a joint go beyond its limits

A cable of a machine broke, a joint was held or a stop was pressed, and for 10 ms or longer a joint was more
than 2 % faster than its `speed`, or its gear gave more than its `torque`. It is an error if the drive did work on the joint
meanwhile: nobody commands it any more, and it goes on, or it runs away. A joint that only falls gets
a warning; a brake, a drive that damps, or a counterweight keeps it slower. What the same scenario shows without any
attack is told once, as R013. A joint without `speed` and `torque` cannot exceed them.

### R016 - A stop does not take the force from a drive

After the time that `within` allows a net of the stop is outside its range, or a drive that the stop cuts goes on working:
it gave the joint more than its rotor held at that moment and more than its torque does over one degree. A drive that only
damps takes work and is no finding. What a stop cuts reaches a drive on the same board, and through the wires of cables on others.

A drive that no stop of the machine reaches is looked at all the same, for whoever presses the button expects that it stands. If it
works on, that is an error, also if this stop is there for other drives: nobody can stop this one. If it did not work at that
moment, a note says that it was not judged. A drive that another stop reaches is judged with that one. J020 and J021 look for the same in the circuit; this one looks at the motion.

### R017 - A machine does not go on after a loose plug

All wires of a cable were open for 10 ms, as a plug is that somebody hits, and what the scenario promises for the time
from 100 ms later on does not come true. A device that lost its supply has to start again by itself, one that lost its
partner has to listen again, and whoever commands them has to notice that they begin anew.

### R018 - What no scenario asks for

An instrument of the harness, such as `BenchLoad`, can do more than anybody wants of the device: draw
100 A, short its output. The attacks turn a stimulus that its package calls `instrument` only as far as
the scenarios of the source do, and one that no scenario sets not at all. It is named here. If the
device has to live with it, a short circuit of its output for instance, say so in a scenario.

### R019 - The device works, but a little beside a promise

The attack is over, and more than 10 seconds later every promise of the scenario is kept but for voltages,
currents or frequencies that lie outside their limits and at most 5 % from what they were before the attack.
Without its supply for 2 seconds it is the same. The message has both values. Such a device is not stuck: either
the limits are narrower than the device needs, and `expect` should give them the room, or the attack has left
something behind that should not stay. It counts as a failure until the source says which. A promise missed by
more, or a text that does not come, is `R004`.

### R020 - More volts than anybody has tested

A spark is over in some hundred nanoseconds, and while it lasts a resistor behind a contact has thousands of volts across
it. Its datasheet gives a limit for good and, by IEC 60115-1, one of two and a half times that for some seconds; most say
nothing of nanoseconds. In truth the spark may jump over the chip, and its value change. With a ceramic capacitor it is the
same: it is tested at two and a half times its voltage (IEC 60384-22), KEMET has one for 16 V that bears 12 kV of a charged
person, and another may be pierced. And a pin may go higher than anything that its package says of the part, without a limit
of its own (`absolute`) and without a supply that its protection leads to. Neither harm nor
safety is claimed, so this is a note and the verdict of the attack is that of the other parts. A clamp right at the contact, in
front of the resistor, is the usual way out.

### R021 - Firmware gone mad breaks a promise

`nihilo redteam` (`nihilo redteam mad` for this alone) replaces the firmware of all controllers of a device by one that holds each pin in
some way for a whole scenario: all open, pulled up, low, high, at 1 kHz, every other one against the rest, then each alone low
with the others high, high with the others low, and at 1 kHz with the others high.

- An error: something that `safety { .. }` promises does not hold then. The message has the worst value, the moment at which the promise was
  broken for the first time, and the simplest way to hold the pins that is as bad as the worst, but for a hundredth. A second barrier
  is often blind because a pin sits on its node: a resistor between them, large against those of the node, or a barrier of its own helps.
- A warning: a part of the harness said what the scenario promises that it never says, such as a model of a hand that calls "over 46C". A
  scenario may promise what only sound firmware keeps, so this decides nothing. What has to hold whatever the firmware does belongs into `safety`.
- R003 beside it names other parts than the controller that the pins load beyond their ratings, also as a warning: voltages and peaks at any
  moment, heat and currents in the worst second. What the second half of a shorter scenario has of these counts as if it went on, for the firmware stays mad.

Judged are scenarios with one device that `safety` does not call accidents, and only if something is promised in this sense; a promise after `when` only in scenarios
in which that act comes. Currents and frequencies are averages over a second, or with `within` over a hundredth of a second and less. That nothing is found does not mean that there is nothing: a
circuit that wants a beat may need another one than 1 kHz, two pins against all others are not tried, and firmware is mad from the beginning, not in the midst of its work.

### R022 - No scenario shows whether the device notices this

A stimulus of the world outside was turned to both ends of its range in every scenario, and each promise found what it found
before, to 1 %. That the device "stood" it says nothing: it may not have looked. If the part is there so that the device
notices this, write a scenario in which it is at work and promise what it does then. If the stimulus is there for
something else, all is well, so this is a note.

For each stimulus ten times the length of the usual scenario is simulated at the most, or 4 s if that is more: scenarios that
turn it themselves first, then the short ones. Those for which that was not enough are named in the message; whether they would
have shown it nobody knows. A short scenario that promises the same is tried.

An attack on such a stimulus ends as "not judged" and never as "unharmed", and its line begins with `open` in place of `ok`: nothing broke, and nobody
has looked. That stops no package, for not every stimulus is there to be noticed.

### R023 - Values that no scenario goes to

The attacks turn what sensors measure to both ends of its range, and the air to both ends of `limits`. What the device then
measures and tells is not held against it, for no scenario says what would be right: only that nothing breaks and that all is
well afterwards. A thermometer that shows 65531 for -5 degrees passes. This note names how far the scenarios go. For
values that the device will meet beyond that, write one that promises what it says and does there.
A number that no piece shares with the next, how wide the slots of a disc were cut, is no event: with `differs` at the stimulus
every promise of every scenario has to hold at both ends.

### R024 - What goes on while a bus is held

While a bus is held a device owes nothing, for it cannot know what its sensors would say. This tells what it does in that time: the data
line of each I2C bus is low for a second, in the usual scenario and in those in which something else takes power, and the
second half of that second is compared with the same device left alone.

- A warning: a controller that has time to rest otherwise does nothing but wait in a loop. A sensor that is dead stays so, and then
  this device is dead as well, however happy its watchdog is. Give up after some milliseconds, say so, go on with the rest.
- A note, or part of that warning: a load of the harness, a motor or a servo went on with half of its power or more. A
  fan may do that. A heater that this sensor watches may not: switch it off once nobody answers, write into `safety` what
  has to hold then, and `nihilo faults` breaks the sensor for good and holds it against that.

A load that comes on later than ten times the length of the usual scenario is not waited for.
A core that is never at rest is not told from one that waits, and a bus of another kind is not held.

### R025 - Something moves or gets warm, and firmware gone mad was not tried

The device has firmware and a motor, a shaft or a part whose model tells how warm it is, but no `safety { .. }` with a scenario, so nothing says what has to hold when the firmware
does the worst it can (R021), and that was not tried. It is a warning, so that nobody reads the other attacks as if they had shown it. Write what has to hold, such as
`current motor ..2A` or the voltage of an enable line after a button. A heater whose model does
not tell its temperature, such as a row of resistors, is not recognised as one.

### R026 - Scenarios in which nobody tried other pieces

`differs` at a stimulus says that every piece has a value of its own. A device with another piece is another device: scenarios are
played with it as `nihilo sim` plays them, from the first moment without any charge and with every step, and every promise that the usual piece
keeps has to hold. That is done with each such stimulus at either end, with all of them at the lower and at the upper ends (`tolerance every piece
low`), in each scenario that finds a difference. Every
device has resistors and capacitors that differ, whether its source says `differs` anywhere or not: two corners of `tolerance`, everything low and everything
high, and two random devices are played through every scenario. That may take as many simulated seconds as all other attacks together, or five minutes: the
shorter scenarios come first, and what no longer fits is left out. One that is longer than a minute and
than ten times the usual one is left out, unless no shorter one finds how some piece differs, and so is one with another number of
devices; this names it. The other corners and random devices are judged by the usual scenario alone. A stimulus that the scenario sets itself
keeps that value, for that one is about a certain piece, and the supply is what the scenario says.
To see such a run, write `set PART.STIMULUS VALUE` as the first line of that scenario and call `nihilo sim`: it is the same run.

### R027 - Scenarios that a device at work cannot play

An attack finds the device at work and does not switch it off: what a scenario does to the only supply is left out, and one that begins
with a button may find that it was pressed long ago. A scenario that does not keep then what it keeps from power-up on, or from which such a step was left out and which finds
nothing, is no witness of what the world does. These are named if nothing else shows it. Write a scenario that begins with a device at work and promises the
same, or say `differs` if it is no event but how pieces differ: those are played as they are written.

### R028 - A supply below ground, and nobody says what the part bears

The attack takes a supply pin more than 0.3 V below ground, as a supply does that is put in the wrong way round, and the package
names no lower limit (`absolute ..18V`), mostly because the document has none. Most chips are a diode in that direction and die of the
current. That the device works again in the simulation is no proof then: the verdict stands beside this warning and says nothing
about the part. A diode or a transistor against wrong polarity keeps it away; a lower limit in the package, from the datasheet,
makes it a matter of R003.

### R029 - Below zero a temperature is taken for another one

No scenario takes this sensor below 0 °C, though `limits { ambient .. }` or its range does, so the attacks set it to -2, 2 and 6 °C and to the
hottest, and compared what the device did. Either a number that a terminal reads goes straight with the temperature above zero and leaves
that line below: 65531, 253 or a sign that is gone. Or a pin of a controller does at -2 °C what it does in the heat, and something else at 2 °C: the fan
runs in the frost. Most sensors give a number in two's complement: keep it in an `int16_t` or `int32_t` before you compare, shift or print
it, and print the sign when the whole part is 0, too.

It is a warning, for some devices do so on purpose: an alarm for too cold and too warm whose lower limit is 0 °C. A scenario that takes the sensor below
zero and promises what is right then ends it. What a display shows is not compared, nor what a device sends by radio.

### R030 - There is no attack of a kind that was asked for

`nihilo redteam first` strikes contacts, and a board whose wires are all soldered has none: nothing is made, and nothing is proved. Not one
attack that did harm among none would read like a board that bears them all, so a kind that is asked for by name and does not exist here
is an error. Whatever else was asked for has been made and stands in the report. `nihilo redteam --list` names what there is.
Without a name `nihilo redteam` makes whatever attacks there are and says nothing about the kinds that are missing. `nihilo fab` may
go on without them, too, and says in its text that there were none.

### R031 - Nobody listened for long whether a device says something by itself

`expect term never "e 6" to 450ms` is kept by chance between two times that a device says so by itself, and then an attack would be blamed for the
next time. So the device is listened to for a minute or more while nothing happens to it (`R004`). One that takes very much computing, a motor
whose every pulse counts, is listened to only until that has cost about five minutes of a processor, and at least for as long as the scenario takes. The
limit is a count of work and not a time, so it is the same on every computer. The note names the scenarios, for how long, and the words that
did not come meanwhile. Nothing is judged less strictly for it: they are taken for words that the device never says by itself. Should an attack
be blamed for one of them, play a scenario that is long enough and in which nothing happens, and look whether it comes.

## Records of real devices

`nihilo replay FILE` plays what the black box of a device has written (`firmware/black-box`) to the
simulated one.

### H021 - A record that cannot be read

The file has no complete box: lines are missing or changed, or it is from a newer version. The number after
`@end` tells whether each character has arrived. Ask the device for its box once more and save everything
from `@box` to `@end`. The lines before and after do no harm; of several boxes the last one counts. Without
a file, `nihilo replay` looks for `*.box` in `records` of the project.

The box knows what the firmware noted, not that a supply was at 24 V or a plug was in. If the harness does not start that
way by itself, `--like SCENARIO` begins as that scenario does at 0 s; a record that is kept remembers it. A box that
came over CAN is a list of frames as `candump` writes them, `702#1122` or `702##11122` at the end of a line: the
characters in the frames of one identifier are put together.

A computer may notice only two seconds after a reset that the USB port of the device was gone (Windows 11 took 2.1 s), and what is sent
until then is lost: wait, or send the line again, until the box comes.

### H022 - The record names something that the design does not have

An input of the box is called like the knob of the part it comes from, `sw.pressed` or `env.temperature`,
or `ambient`; a command like the terminal in the harness from which it came. Only then does the replay know
whom to give it to. The same code stands for a value outside the range of the knob: note it in the unit of
the knob, and tell with `per_unit` how many of the noted numbers one unit is.

It also stands for a start of the program from which the record cannot be played. A box may have several, for its RAM
outlives a reset. The replay takes the last that came from outside, a supply or a reset, and says which others there are;
`--start N` begins with one of those and ends before the next. What a program did before its watchdog bit belongs to the start before.

### H023 - The record is from another firmware

The channels of the box in the record are not those of the box in this project. Check out the state
of the project that is in the device and replay the record there. Two programs with the same channels
cannot be told apart by their boxes.

### H024 - The simulated device does not give out its box

It was sent the line that the record names as the one which asks for the box, at the terminal from which the
record has commands, or the first in the harness, and did not print a complete one within 20 seconds.

### H025 - The device does something else than the simulation

The message has the first moment at which the two part, counted from the start of the program, the channel, and
both values. Everything before that was the same. Then the replay asks what in the design would have to be
different for the simulated device to do what the real one did: a supply, its cable, a resistor, a capacitor, a coil, a
motor, a knob that the box does not note, the air. It tries one at a time, with all other parts
anywhere within their tolerances, and names those that explain it, the best first. Several can explain it equally well,
the two halves of a divider for example. Measure them at the device.

When none explains it to the end, it asks the same of every solder joint of a part with more than two pins, and of solder
or dirt between each net and the ground, the supply, and its neighbours on the same part.

When nothing explains it, it may be two things at once, a crack that several parts share, something that lasted only a
moment, such as a supply that dipped, or something that the simulation leaves out. A quantity that is `never noted` in one of
the two is a difference as well: a sensor that does not answer.

### H026 - A difference that tolerances explain

The device is not like the simulated one with its nominal values, but like one whose parts deviate as much as they are
allowed to. It is one of the pieces that this design makes; the report says how one such device deviates. If it
should not do that, ask for closer parts.

### H027 - The box has forgotten the beginning

Its ring was full, and the oldest changes were overwritten. The simulated device starts a second before the
oldest change that is left, with the inputs of that moment. What the program had already counted or stored then
is not in the simulated one. Give the box more room, or let it leave out smaller changes with a
larger `step`.

### H028 - Inputs that come at another time

The replay moves each input until the simulated firmware notes it at the moment the real one did. Here that did
not succeed within 25 ms. Note an input where the firmware reads it, each time it reads it.

### H029 - The record begins too late to be judged

A state of the program is another one than in the simulated device from the first moment that the box still knows.
What brought the device there, a command or a count, came before and is overwritten, so nobody can tell a defect
from a past that is not known. Give the box more room, or stop it earlier, and record it once more.

## Hazards: one part breaks

### H001 - Nothing says what has to hold when a part breaks

`safety { .. }` is there, or a `when` in it, but without a promise. One line that fits this device is
enough: `temperature any ..150C`, or `when press stop { current motor ..50mA within 100ms }`.
`nihilo explain language` has all of them under "When a part breaks".

### H002 - The sound device breaks a promise

Before anything is broken, every scenario runs once, and in each the promises of `safety` have to
hold: `57C in warms` where `temperature pad ..55C` is promised. First the device or the promise, then its faults.

### H003 - A fault is dangerous

With this one part broken a promise is broken as well. The message names the fault, the promise and the
worst that was seen; the help says in which scenario and at what moment the part broke, and whether
anybody was told. `a`, then `b`: the first fault overloads another part, and that breaks too. What helps
is a second way that does not go through the same part: another switch in series, a watchdog, a resistor that holds the gate.
If the scenario is one in which already the world outside is at fault, name it under `accidents`. If the
fault cannot happen here, `exclude` it and say why.

### H004 - Nobody is told of a fault, and then the next one is dangerous

Alone it does no harm, but no terminal, lamp, display or sounder says anything that it does not say in the
sound device, also not at the next start, and every promise about what one can see, hear or feel is
kept. So somebody goes on using the device, and with a second fault, or in an accident, a promise breaks. Let the
device try this part at each start and say so.

### H005 - There is no such fault

An exclusion or the command names a fault that this device cannot have. `nihilo faults` lists all it
can, in the words that `exclude` takes: a part and what it does, `q always-on`, or two pins that
touch, `u.P1 to u.P2`. The path of a part alone means all of its faults. A harness part does not
break by itself unless its package says how: `fails stuck at 1 "its contacts weld"`.

### H006 - An exclusion that is not needed

`exclude` is there for what would be dangerous. This fault was played all the same, and nothing
happened. Take the line out, so that the others stand out.

### H007 - Nobody knows this temperature

A promise about the temperature of a part, in `safety` or as `expect temperature` of a scenario, needs somebody who knows it. The model of a harness part
tells it with `nh_tell(p, NH_TEMPERATURE, celsius)`, and `tells temperature` in its package says that
it does. Of a real part it is computed from its heat and the thermal resistance that its datasheet
gives, `rating { theta-ja 60C/W }`.

### H008 - Not decided

Nobody can say whether this fault is dangerous. The quantity still came nearer to its limit after 600
seconds, or after about half an hour of a processor: a scenario that begins nearer to where it ends decides it. Or the simulation of the broken
device gave up, and the message says why. With a switch where the fault is even the sound device may be too slow to be played: that of a pin at
the bridge of a converter, for one, has each of its pulses played. Then nobody waits longer than some twenty minutes of a processor. How much there is
to do is counted, not timed, so every machine gives up at the same point.

Many faults share one circuit, with a switch where each of them is. Before any of them is put in, the sound device is played with these
switches and has to keep every promise there as well. If it does not, none of the faults of that circuit is judged, and this is an error.
A promise that a contact of some milliohms breaks needs more room. If it has that, please report it: the simulation is wrong.

### H009 - No story shows what a fault does

With this fault no net was different by a millivolt and a thousandth, no text and no light. That is no
proof that the part does nothing: a capacitor against interference is one of these, and so is a part
that no scenario uses. Write a scenario that needs it.

### H010 - Something was left out

A clock of a controller that runs at half or twice its speed cannot be played yet, nor can a scenario
with several devices, and `--rounds` leaves out what comes later. Nor is a fault that comes after another one, or beside it, if the circuit with the
switches of both takes too long (H008): it is named with those after or beside which it was not played. What is named here was not judged.
`report/faults.md` and `order.md` of a package have all of it by name, `order.md` with what came to no verdict (H008).

### H011 - Nobody is told of a fault, and the source forbids that

The same as H004, but the block says `second-fault after start`: this device has to find such a fault
by itself before it is used again.

### H012 - A `when` that proves nothing

What it promises was true in every scenario already before the act. So it would also be true if the act
had no effect. Promise what the act changes, and write a scenario in which that is different before: a
motor that runs when somebody presses the stop.

### H013 - A device that heats or moves something has no `safety`

A motor, a servo or a part that tells its temperature is in the device or stands beside it in the
`harness`, and nothing says what must hold even when a part of it is broken. It is a note: not every motor can hurt somebody. One line of
`safety { .. }` answers it.

### H014 - Neither `check` nor `sim` tries `safety`

The block is read and its names are checked, no more: a scenario may pass while a single broken part does what the block forbids.
`nihilo faults` breaks every part once and judges by the block. The note stays after that, since `check` does not know
which source was tried; a run says in build/faults/faults.md what it found.

## Production test

`nihilo fab` works the test out and tries it on simulated boards: good ones that differ as
much as parts may, and one for every mistake an assembly line can make.
`report/coverage.json` names the step that finds each mistake, or why none does.

### Q001 - No contact reaches ground

The jig touches test points and round plated holes. None of them is on ground, so it can
measure nothing and feed nothing, and the test is empty. Add a test point
(`GND -- tp: TestPoint`), or leave `test-points auto` on, which does it for you.

### Q002 - A supply cannot be fed

Every supply that the board gets from outside has to come from the jig. This one has no
contact, or the source gives it no voltage (`net VBUS 5V`). Without power only the
resistances and capacitances of the resting board are measured: neither the regulator nor
the firmware is tested, and most sensors and chips could be missing without anybody
noticing.

As a note: the jig feeds a supply that the board should make by itself. It feeds what the parts
of `harness` feed, and measures every other supply that has its voltage then, so that a missing
diode between two of them is found. This one stays without, because a switch in between is off,
or because the net that `harness` feeds has no voltage in the source. All that it needs to work
is tested, but not the parts through which it gets its voltage. Give the net that comes
first a voltage (`net BATTERY 3.7V`); behind a switch look yourself whether the finished device
comes on.

### Q003 - The jig does not hear the firmware

What the firmware says on a serial line tells more about a board than anything else: that
the chip runs, that the sensor answers, that a divider has the right resistors. Here there
is no firmware, or no scenario says what a terminal receives, or no contact reaches the
wire on which the board sends. The test then knows the board by its voltages, its current
and what a person sees. Connect a `Terminal` in `harness` and `expect` a line of text from
it; test points on both wires come by themselves. A `SerialNode` or, for RS-485, a `PairNode` of
`world/serial-node` does as well; of RS-485 the jig needs both wires, as it does of a CAN bus with a
`CanNode` of `world/can-node`.

A board whose only port is the one its chip has over USB is heard through its socket: the scenarios
`expect` lines from the `Computer` in `harness`, and a cable leads from the computer beside the jig into
the board. The warning then says that no contact of a connector leads to the two wires of that computer.

As a note: a contact reaches that wire but not the one on which the board listens. The jig
hears the firmware and cannot talk to it, so nothing that needs an answer is tested.

### Q004 - The jig cannot write the firmware

No contact reaches the programming pin, or only one of the two of a chip that has SWDIO and SWCLK. Nothing that needs a running firmware is tested.
Add a test point, or buy chips that come with the firmware in them and test the boards by
hand.

### Q005 - A step was left out because good boards do not pass it alike

A scenario says that the device does something, but in the jig, which has no cable and no
other device at its connectors, a simulated good board does not do it, or good boards at
the edges of their tolerances do it so differently that no limit would fit all of them, or it
does not happen any more if somebody lets time pass between the steps. The
message says what one of them did, and names the property of a part, of the room or of the
supply that alone makes the difference, if there is one. Where that is up to the test bench,
`bench` in the package narrows it. The step is not part of the test; what only it would
find is in the coverage as not found.

Without a step the board comes to the next ones earlier, or in another state. So good boards go
through all that is left once more, and what they fail then goes in the same way, until they pass
the plan as it is written.

### Q006 - A step was left out for want of time

The test of a board may take the operator 70 s, putting it in and taking it out included, and up to 180 s for steps
that find a mistake in every 2 s that no other step finds. This one finds such mistakes, as many as the message says,
but too few for the time that it takes.

Most of the time goes into what a person does: hot air on a sensor alone takes 8 s. A command
in the firmware that starts the same alarm, and a scenario that sends it, make room for other
steps. What it starts has to last a few seconds, or until a button is pressed: the operator
reads the question before listening.

### Q007 - A good board fails

The jig does to the device what no scenario does: it feeds the supplies directly, holds the
chip empty until it writes it, and measures. The simulated good board does not get through
that. Most often a supply rises too slowly behind the current limit, or the chip holds its
programming pin. The message names the step and what was read there; for a supply also the limit and
the part that takes most of the current. The jig gives 3 A at most. It gives twice of what a good board takes in the state in
which it takes most: a stimulus of a part on the board with `bench MIN..MAX`, such as how full its cell is,
is tried at both ends. That is an average over half a second; a good board that does not get its voltages behind half of the limit, for
what fills capacitors or a cell at first, gets more. `fab` looks for this before the attacks. No plan is written,
because without power or firmware nothing is tested. Any other step that a good board fails is
left out, see Q005.

### Q008 - No room for a contact

The net has a test point or a round hole, but no contact gets to it: it would stand less
than 2.4 mm from the one of another net, and the usual spring contacts do not fit any closer;
or something is in the way, a part beside it, a screw, the edge of the board; or with a contact there
no jig can be made, because a wall of it gets too thin or a plug has no way. The net is not
measured. Move the test point, or give the net another one.

### Q009 - Contacts on both sides

Spring contacts reach most nets from the solder side, but the one named only from the
component side, usually because the source has a test point of its own and does not say where
it goes. The jig then needs a second plate that comes down on the board, which costs more
and takes the operator longer. `place NAME bottom` brings the test point to the others. With
`test-points top` it is the other way round: the net named is reached only from the solder side.

### Q010 - The test takes something for granted

A scenario changes what is named here, the light on a sensor or the weight on a scale, so the
simulator cannot let it be anything on a good board: in the light the display is on, in the
dark it is not. The limits then hold only for the value it starts with, and a good board fails
on a bench where it is another one. Say in the package what there is where boards are tested:

```
stimulus lux 0 0..65535 bench 100..1000 "light on it"
```

The limits then allow for all of that, and what depends on it is no step. For the property of a
piece, such as the error of a sensor, that is its whole range. If a person can measure it on the
bench, add `ask` (docs/PACKAGES.md, "Stimuli"): the test then holds what the board says
against that, instead of letting pass whatever some bench could make it say. Leave it as it is where the
value never differs from the start on a test bench, such as a fault that only a scenario
brings.

### Q011 - A scenario that the jig cannot play to its end

The steps of the test come from the scenarios. At the jig there is a person and a terminal: they
type a line, press a button, blow hot air or breath on a sensor, and do what a package says that a hand
can do: `stimulus gap .. hand "Hold the magnet at {}." "把磁铁放在 {} 处。"`. At the first thing that is none of
that, a light set to 200 lx, a supply that sags, a cable that is pulled, the test leaves the scenario,
for what comes later may depend on it. The message names it. If commands or touches follow,
give them a scenario of their own:

```
scenario commands for 2s {
    at 1s send term "test\n"
    expect term "TEST ok" by 1.5s
}
```

What a voltage of the harness is from the start, `at 0s`, does not matter: the jig feeds the board
as the source says. `nihilo explain fab` has all of it under "Production test".

### Q012 - The current asleep is not tested

A scenario promises that the device takes less than 1 mA from its supply for a while, and no step of
the test tells a board that keeps this from one that does not: the supply of the jig shows tenths of a
milliampere, and nobody waits there until the device sleeps. A capacitor that leaks or a chip that is
damaged can empty the cells in weeks and pass. Read the current on some boards of every batch with a
meter for microamperes in the lead of the supply, or on all of them if a year on batteries is promised.

### Q013 - A part complains on some good boards

The test is worked out on simulated boards whose parts lie at the edges of their tolerances. On the usual board
nothing is wrong; on some of these a part says that it would not bear what happens to it, or that it cannot work
like this. The message has its words, and names the property that all those boards share, if it is a single one.

There are two reasons. The device leaves no room: a resistor sets a limit so close to the edge of what the chip
takes that some pieces are beyond it; choose another value. Or the package is wrong: its behaviour in C
computes with a number that belongs to an element of its `model`, such as a current of 10 uA, which is another one in
another piece. `nh_amps(p, ELEMENT_..)` asks the element what it has.

Such boards read something else than the others, so the limits of the test are wider than they need be, or a step
is left out (Q005).

### Q014 - A test point would be worth its place

No contact of the jig gets to this net: it has no test point, no round hole and no place for a spot of
bare copper on the side that the jig touches. With one the test would find at least three mistakes more, which it
now lets pass. Give the net a test point (`tp: TestPoint`, `tp.P --` the net, `place tp bottom` unless
the board says `test-points top`), or leave more room around its tracks. The test is right without it, and finds less.

### Q015 - Nobody presses a button in the test

Every button is pressed at least once, if there is a way to see that something comes of it. For this one there
is none: no contact of the jig gets to its net, so nothing can be measured while it is held down, and no step
that is left asks for it. A board whose button is broken or not soldered passes. Give its net a test
point (`tp: TestPoint`, `tp.P --` the net), or write a scenario that presses it, `at 1s press sw`, and then
expects what the device says or shows.

### Q016 - A few good boards do not speak for all

Only where `NIHILO_EVERY_BOARD=1` is set. `NIHILO_FEW_BOARDS=1` has the limits of the test come from a few good boards and their opposites from
the firmware on. Here all boards start, and one of them reads something that the limits of the few would refuse. The message names the step
and the reading. Nothing is wrong with the device: plan its test with all boards, as without either word.

## Bodies and joints

### B001 - A robot description is not proper XML

The file cannot be read any further than the place shown: something is not closed, a value has no
quotes, a name is given twice. Definitions of entities in the document type are not supported.

### B002 - Something in a robot description is not what it must be

An attribute is missing, is no number, or has too few of them; a joint or class is named that does not
exist; or a shape needs a mass that nobody can work out, such as a mesh in a body without `<inertial>`.
The message names the element.

### B003 - A robot description uses something that is not modelled

Leaving it out would make the robot move differently, so nothing is read. Not modelled are ball joints, closed
chains (`equality`, two joints that carry one link), joints that follow others (`mimic`), tendons that pull, soft bodies, `gravcomp`, muscles, several actuators on one
joint, and elements that stand for many others (`replicate`, `include`). The hint says what to write
instead.

### B004 - Part of a robot description was left out

Reading: the robot moves, but not entirely as the file says. Left out is the law of an actuator other than
`motor` and `position`, or the resistance of the air. Meshes, contacts and pictures are left out without
a word.

Writing: the format has no word for something that the robot has, such as the losses of a gear in MJCF, or
rotors, springs and servos in URDF; or no package says what brakes the shaft of a motor, as `drag` in N m
and `drag-speed` in N m s/rad, or `friction` and `viscous` of a servo. Whoever uses the file sees a robot that moves more easily.

### B005 - Bodies that cannot move like this

A link or joint is impossible: moments of inertia that no mass can have, a joint that moves
nothing that weighs, an axis without direction, a range whose lower end is above the upper one, a
gear with ratio 0, a free link that hangs on another, two links of one name, more than 64 links,
a pad without stiffness, or a block with an edge of 0.
Give the values in kg, m and kg m2 about the centre of mass.

### B006 - A reduced joint does not show everything

A joint without its circuit and firmware is fitted to runs of the whole thing, and can only know what these
show. As a warning: the runs never asked the joint for more than it can do, so the reduced one has no
limits; add a step so large that the motor gives all it can. As an error: a run is empty, its curves differ
in length, or the motor did nothing in it. For a joint that is only watched the warning also says that nobody has measured the
current of the supply.

### B007 - A record of a machine cannot be used

A record is a table with commas: first a line of names, then a line for each moment. It needs `time` in seconds, rising,
and for each joint of the robot where it was told to go and where it was, `<joint>.command` and `<joint>.angle` in radians, or
`<joint>.command_deg` and `<joint>.angle_deg`. `<joint>.volts` and `<joint>.amps` may stand beside them, both. It begins while the machine stands still, and every joint has to
move in it. The message says what is missing.

### B008 - A record hardly shows some values of a joint

The values named have an uncertainty of more than a tenth: the machine would have moved almost alike with quite different
ones. Take them for what they are, or record more: fast steps show the rotor and the delay, slow turns the
friction, different angles held against the weight the stiffness. A joint that carries next to nothing shows only
its stiffness in proportion to its damping.

### B009 - Nobody says how heavy a rotor is to turn

The rotor of a motor turns many times faster than the joint, so behind a gear of 15 to 1 its moment of inertia counts 225 times. Without it
the joint speeds up too easily. In a simulation the model of the motor says it with `nh_inertia` when it wakes, and from then on that counts; before
that, and in all that is not simulated, such as `nihilo motion`, it counts nothing, or behind a gear with `stiffness` or `backlash` a hundredth of what
hangs on the joint. Give the moment of inertia in the package of the motor, `param inertia number 0.000056` in kg m2; data sheets often have it in g cm2, 1e-7 of that.

### B010 - `joints.toml` does not fit the machine

The page of `nihilo view --page`, and `nihilo sim` for a machine that is too large to be computed in full in minutes, move joints that are a few numbers each. What the firmware of the boards knows and the source does not, how the joints are ordered about, stands
in `joints.toml` beside `nihilo.toml`. The message says what is missing or fits nothing. Values are SI; places are degrees, or metres of a slide.

    every = 0.002                 # s from one order to the next

    [kinds.drive]                 # as many kinds as there are
    numbers = "../joint24/watched.json" # B011
    kp = 120                      # N m/rad and N m s/rad that the orders say; not for a servo, which hears a place alone
    kd = 3
    torque = 8                    # N m, the most that the orders allow; may be left out
    fast = 2.15                   # rad/s above which its firmware does not push here; may be left out
    speed = 2                     # rad/s, rad/s2, rad/s3 on the way to a goal
    acceleration = 8
    jerk = 100
    weight = true                 # orders bear ahead what hangs on the joint; else its spring does
    inertia = 0                   # kg m2 that they speed up ahead
    bus = "joints"                # a `bus` of the machine: orders come one after the other, each a frame later
    late = 0                      # s besides
    volts = 12                    # V at a joint whose board makes them itself; may be left out
    every = 0.002                 # s, where a kind has its own
    motor = { ratio = 15, rotor = 1e-5, efficiency = 0.8 }   # only for joints that have no `drive` in the source yet

    [joints]                      # the kind of each joint that moves
    elbow = "drive"

Where they go stands in the scenarios of the machine: `at 400ms go elbow 30deg`, or the line that `commands` describes. A file `watch.toml` with plans is what this was called before.

### B011 - The numbers of a joint cannot be used

A file `watched.json` beside a board, or `servo.json` beside what orders a servo about, stands for a whole joint on the page of `nihilo view --page` and in the quick way of `nihilo sim`: motor, circuit and firmware. `about` says in words what it is
and where it comes from, and `rotor` is kg m² at the shaft. What hears place, speed, torque and stiffness in each order says with `ratio` behind which gear all else was seen, and another gear in a
machine is worked out from it; its `numbers` are the values of `rt/nh_watched.h`. What hears a place alone has no `ratio`: its `numbers` are those of `rt/nh_servo.h`, all at its own shaft. `tried` holds the volts, speed, torque and air of the runs, beyond which the joint is named, and `apart` for each run that the
numbers were not made from the degrees at its worst moment and the shares by which torque and current were off: an empty one says that nobody has measured it. A value may not be below 0.
`alone` names the machine in which `nihilo sim` has the joint in full (B012).

### B012 - A joint cannot be judged alone

Where a machine is too large to be computed in full in minutes, `nihilo sim` takes the seconds around the moments that pressed a joint hardest while it moved with a few numbers, and gives them to that joint in full: its
board, firmware, motor and gear, with the same orders, the same volts, and at its shaft what the rest of the machine did to it. That run is a machine of its own in `build/judge/SCENARIO-JOINT`,
and is judged by all the rules there are. The joint passes if that run passes, the joint still runs at the end and it was never further from the watched one than `follows`.

For that its file of numbers says in `alone`: `machine`, the directory of a machine with this joint and nothing else; `joint`, its name there; `orders`, the `world/can-node` that
gives orders to node 1 as `firmware/joint-can` reads them, or for a servo the `world/serial-node` that writes goals to servo 1; `supply`, the stimulus that sets its volts; `carries`, the macros of the board that are taken over from the machine that was
watched; `warm`, the stimulus that takes the K of its motor above the air, such as `iron` of `motor/brushless`; `follows`, degrees.
Without `warm` it begins cold, and the text says how warm it was if that was more than 2 K. The source of that machine ends with one scenario that makes the joint ready, and the line of its joint ends with `safe damp`, or whatever it does without orders, and the limits, which are
replaced by those of the watched one. Board, ratio, efficiency, stiffness and backlash have to be the same in both.
A joint for which the source has no `drive`, only the `motor` of its kind in `joints.toml`, may sit behind another gear: the shaft goes the same way, and what stands in the run at the joint
is that much faster and weaker.
Of a servo, whose board is the hub that orders it about, the part has to be the same with the same values. It hears its goals at the moments at which it heard them in the machine, with the share of
the volts that its numbers say, and is asked at the end whether its torque is on and what faults it has.

**Whoever leads the joints**, such as the hub of `examples/arm6`, is played from the first line of the scenario to the last, with its circuit, its program, the servos on it, the cables, the bus and the bodies; in the
place of each board at a joint stands one of a few numbers. The file of numbers names it in `stand_in`: `device`, a directory with a device that has the same plugs, `part`, the
`world/watched-joint` in it, and `takes`, which stimulus of that takes the place of which macro of the board. The part has to have the same numbers as the file. What else the source names of the board, such as the pin that a stop cuts, has
to be there as well. That run is in `build/judge/SCENARIO-led`. It has to pass by itself, and to lead each joint where the few numbers had it, within `follows`; else S048.
The unit stands in `hw/main.nhl` in a line of its own, `j1: Joint24(NUMBER: 1) { .. }`, neither in a `repeat` nor in a machine within.

## Files and tools

### T001 - A file could not be read or written

The message carries the reason given by the operating system. A file that `fill` names lies in the project, and its name begins at the
directory of `nihilo.toml`. A limit for the size of files (`ulimit -f` on Unix) is told like this, too; `init` and `decompile` then take back
what they had written.

### T002 - `sim` cannot run it like this

`--wrap SECONDS` lets the clock of the firmware begin anew so long after the start. It is for a single device, takes 1 ms to 49.7 days,
and says so when no firmware has the clock of `hal.h` in it: a finished image is never touched.


`nihilo sim --live` opens a pseudo terminal for every serial cable that ends at a computer, and
runs one device or one machine at a time. On Windows it listens on a TCP port of 127.0.0.1 instead. The message
says what is in the way: this computer has no pseudo terminals, something forbids to listen, or the scenario has
several devices. At `build/live/control` it means an action that only a scenario can bring about.

### T003 - The two states cannot be compared

`nihilo diff` compares what two sources mean, so both have to compile, and with `--measured` both have to run. The message
says which of the two does not; repair it or name another state.

### T010 - clang is missing

Nihilo compiles firmware and simulations with clang and lld, version 18 or later; older
ones do not know the smallest RISC-V cores. Install them, or let the environment variable
`NIHILO_CLANG` name the program.

- Ubuntu 24.04: `sudo apt install clang lld`
- Windows: `winget install LLVM.LLVM`, or `LLVM-...-win64.exe` from the releases of llvm-project on GitHub.
  Nothing else is needed. It is found in `C:\Program Files\LLVM`; if it lies elsewhere,
  `NIHILO_CLANG` names `clang.exe`, with `lld-link.exe`, `ld.lld.exe` and `..\lib\clang` where the archive has them.
- macOS: `brew install llvm lld`. The clang of Xcode knows no microcontrollers.

`nihilo view --page` also needs the target wasm32 (`clang --print-targets` lists it) and the linker `wasm-ld`, which is a part of lld.
The message says which of the two is missing; the packages above have both.

### T011 - Interrupted

Whoever started the command no longer waits for its result.

### T012 - More errors than anybody reads

After 1000 errors the others are only counted as this one. Repair the first ones: a bracket
that is missing or a file of another kind makes thousands.

### T013 - A step from outside cannot be done

A program that uses `nihilo step` has asked for something that cannot be read, that names a
terminal, stimulus, net or value which is not there, or that goes back in time. Nothing has
changed and the next request is welcome. The first line that `nihilo step` writes lists all
names.

### T014 - A record or its tolerances cannot be read

`nihilo compare` reads what a real device has written to its terminal, and `tolerances.txt`, which says
what may differ. Of a record count the lines that are a name and one or more numbers, `loop_cycles 1042`, or with a colon behind a
name of several words, `4 of lw and add: 12017`; there has to be one.
The first `cycles` of the record is held against the first that the simulated device says, the second against the
second, so the scenarios have to ask for things in the order of the record. A record that `nihilo dev --device` has written is read, too, and held against a simulated board
that is told the same, see docs/DEV.md, "A real board": it needs numbers of the board and one scenario at most, and it is a warning if it does not begin with a start of the board, or if the board ran another program than
the source makes. A line of the tolerances is a name, in which `*`
stands for anything, and `1%` of what the real device says, `10` for so much more or less, or `ignore`;
what stands behind `#` is the reason. Later lines count more than earlier ones. It is a warning if a line is for a
name that nobody says.

### T015 - The size of the cache cannot be read

`NIHILO_CACHE_MB` says how many megabytes the results of earlier commands may take below
`build/cache`: a whole number, `NIHILO_CACHE_MB=4096`. Without it they get 1024. What was not used
for longest goes first, whatever it is, but never what the command that runs has used or made: a
large device can take more than that while a command works, and the next command clears it up.

### T016 - What a guest of the wire asks for cannot be done

Somebody who has come to `nihilo dev` has sent something that is no request, has asked for rows of numbers that
cannot be had, or wants to command while somebody else does, or no device runs yet. Nothing has changed and the next request is welcome.
One commands at a time: `{"do":"take"}` takes the command, and what the world does to the device, `set` and `touch`, everybody
may do at any time. `nihilo explain dev` has the list of requests.

### T017 - Nobody can come to the wire

`nihilo dev` could not listen on a port of this computer. With `--port` another program may have that one; without it
the system chooses one that is free. Something may forbid programs to listen, such as the sandbox of an agent.

### T018 - The one that runs does not answer

`nihilo dev` runs in this directory already, and a second one only asks it. That one did not answer within ten seconds, or it ended while it was asked. Look for it
among the programs that run, end it, and begin anew.

### T019 - A real board is not moved

An order for a board on a cable was not sent, and nothing keeps it for later. A board that says how it is with `firmware/live` is only looked at until three things
hold together: it answers, it runs the program that this source makes, and a person holds the button. Only one order is on its way at a time. Whoever lets go of the button, pulls the cable or
resets the board has to press it once more. So has whoever holds it when a sign of that, which goes to the board ten times a second, came more than 0.3 s behind the last one: the board has stopped by itself
then, and a machine that has stopped does not go on by itself. None of this is an emergency stop: that has a wire of its own.

If the message says that the board has not answered, the order was sent, and it may have been taken or not: no answer came within a second, or the cable was pulled or the board
began anew before it. Look at the board and at what it says before the next one.

A program is sent the numbers that it takes, `takes` of `firmware/live`, and no others: order one that the message names, between its two limits. Of an order with several numbers none is sent then.
It gets words only if it says that it reads them, `text`.

A board that is reached through a network, `--device 192.168.3.112:3333`, is never moved, and neither is one whose program sets `look_only` of `firmware/live`: everybody in that network could be the one who
orders, and a radio is late now and then. Whoever wants to move it plugs its cable in.

### T020 - A real board cannot be reached

`nihilo dev --device PORT` could not open the port, or it broke: a wrong name, a cable that is not plugged in, a port that another program has, such as a serial monitor, or one that you may not use.
On Linux whoever may is in a group, mostly `dialout`. The help lists the ports that are there. The device is simulated all the same, and the port is tried again each second, so a cable may be plugged in
later. The board has to run a firmware with `firmware/live`, or the port opens and nobody says who is there.

With an address instead of a port, `192.168.3.112:3333`, nobody answered there, or the connection has ended: the board is off or in another network, its program waits at another port, or another computer
looks at it, for it takes one at a time. This, too, is tried again each second.

### T021 - The page cannot be arranged like that

`view.toml` beside `nihilo.toml` says how the page of `nihilo view` and `nihilo dev` is arranged. It is not needed: without it the page arranges itself. The button beside the tabs of
`nihilo dev` opens a mode in which one arranges it by hand and saves this file.

```toml
tabs = ["Cockpit", "board"]           # sheets in this order; all others stand under "More"

[[panel]]
name = "Cockpit"
show = ["sw.pressed", "volts V5"]     # a button and a curve
```

docs/LANGUAGE.md, "The page", says what else it may hold and what the things are called. A mistake costs only the line that it stands in, and the message says which. If the file cannot be read at all, the page
arranges itself.

### T022 - A program does not get into the RAM of a board

`nihilo dev --device PORT --load` hands the program of the source to the boot loader that the maker has put into the chip, and that one writes it into the RAM and starts it: nothing gets into the
flash, and with the supply the program is gone. It says what the boot loader has answered and what helps. A board whose BOOT0 is low, or whose reset nobody has pressed since BOOT0 is high, answers
nothing at all.


### T023 - What becomes of answers cannot be read

`NIHILO_ANSWERS` says what becomes of what simulations answer. `keep` is the usual: whoever asks the same again hears it from
`build/cache/answers`. `off` asks everything anew. `check` keeps them, too, but asks again in one of twenty talks with a device and compares; `check=7` in one of seven.

### T024 - What was kept is not what comes out now

A layout, what the rules find on it and what the scenarios do to it are kept and not worked out again as long as nothing changes that they
follow from. With `NIHILO_ANSWERS=check` one of twenty of them is worked out all the same, `check=1` all, and something else came out. This is a
fault of Nihilo and never of the device: please report it. The new result is kept in place of the old one.
