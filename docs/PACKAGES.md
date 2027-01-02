# Packages

For whoever writes a part. How a device is written stands in docs/LANGUAGE.md.

A package is a directory with `package.nhl` and the files it names. In a project it is `packages/my/level/package.nhl`, and the device says
`use my/level`; `packages/my/level/test/` holds a device that tries it out and is no part of it.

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
             price 1.65USD; price 1.17USD from 100; as-of "2026-12-23"      // or in packages/prices.csv
             datasheet "https://.." }

    footprint "DFN-4" {
        dual 4 pitch 0.8mm span 1.6mm pad 0.6mm x 0.4mm
        pin1 -1mm 0.9mm
        keepout 1.5mm x 1.5mm              // no copper under the sensor
    }
    body 1.5mm x 1.5mm x 0.59mm color "#202020"
    opening vent 6mm x 6mm at 0mm 0mm 0.59mm
}
```

What the parts of the registry cost stands in a table beside them, `registry/prices.csv`, not in the packages.

`needs nihilo 1` below the first line says for which Nihilo the package is written, as `nihilo = 1` does in `nihilo.toml` (docs/LANGUAGE.md); without it it is 1.
It stands before the first block: a later Nihilo may have blocks that an older one cannot read.

What the parts of the registry cost stands in a table beside them, `registry/prices.csv`, not in the packages.

`datasheet` leads to the document that the numbers were taken from: on the page of the maker, where there is one that says the same. A
shop's copy stays where the maker has changed the numbers since, or does not let programs in.

**`nihilo import my/level --symbol FILE.kicad_sym --footprint FILE.kicad_mod --spice FILE.lib`** begins one from what you have of the part: its pins with
their kinds, its pads, holes and courtyard, and the `.model` of a diode or of a bipolar transistor. It says what it left out and what the
compiler still misses. Limits, levels, ratings and prices are in none of these files: they come from the datasheet, and so does the proof that the pads are right.
A `.subckt` is not taken over; whether you may pass on what you imported its owner says.

Beside `part` may stand `module` (docs/LANGUAGE.md, "Modules"), `footprint`, `solid`, `gear`, `assembly` and a `driver` of its own.

**`class`** sets the letter of the designator and what the checks expect: `resistor`, `capacitor`, `inductor`, `fuse`, `diode`, `led`,
`transistor`, `regulator`, `mcu`, `sensor`, `display`, `logic`, `connector`, `switch`, `sounder`, `test-point`, `motor`, `servo`,
`battery`, `gear`, `bearing`, `cable`, `relay`, `crystal`, `module` (a board of somebody else's, soldered to this one), `harness`,
`other`. A `fuse` has a small `resistor` in its `model` and the current it carries for good in `rating { amps 500mA }`.

## From a table to a package

Nobody has to write a package for a transistor, a linear regulator, a voltage reference, a diode, a bridge of
diodes, a lamp, a connector, an inductor, a ferrite bead, a crystal, a supervisor, a load switch, a clamp, a Zener diode, a fuse, an
operational amplifier, a gate, a transceiver for CAN, LIN, RS-232 or RS-485, a fan, a driver for gates, a full bridge for a motor, a shunt, an amplifier for its
voltage, a thermistor, an aluminium capacitor, an optocoupler with a transistor, a logic output or a driver for a gate, an isolator for signals or for the two wires of a bus, a comparator, an analog switch, a level shifter, a round cell, a protector for one or two lithium cells, a brushless motor with Hall sensors, an oscillator, a push button, a slide or limit switch, an encoder with a knob, a relay, a photorelay, a varistor, a chip that tells the temperature as a voltage, an electronic fuse, a module that carries power across an isolation, a linear or a step-down charger, or a step-down, step-up or buck-boost converter whose loop lies inside: fill in the tables, and `tools/parts` writes it, with its test.

    python3 tools/parts/parts.py write my-tables/ --to registry --shop shop.csv    # `packages` in a project of your own
    python3 tools/parts/parts.py check my-tables/                                  # what is missing, nothing is written
    python3 tools/parts/parts.py compare my-tables/ --registry registry --nihilo target/release/nihilo    # beside packages made by hand

`my-tables/<family>/<NAME>/` holds `source.csv` (document and order numbers), `pins.csv`, `limits.csv`, `values.csv`, `case.csv` and, where
pads do not stand in equal rows, `lands.csv`. `tools/parts/examples/` has one of each family with invented numbers, and shows which
numbers they want and at which condition. `shop.csv` says what
no datasheet does: `number,maker,lcsc,cpl,basic,as_of,usd`, prices as `1:0.10 100:0.05`, and `supplier` for what is ordered beside the
board, such as a cell, and `mpn` where a number of the tables has `_` for a blank. The prices go to `prices.csv` beside the packages.

- **Nothing is guessed.** A number that is missing, or a `?` where two readers did not agree, gives a line that says which, and no package.
  What no document tells and a model still needs is an estimate and marked in the package.
  A cell that was looked up in the same document later stands with its page in `tools/parts/looked-up.csv`; it fills open cells only. What the
  items beyond the form mean stands beside that list.
- Order numbers that differ in some numbers alone are one part with a catalog. Those that `shop.csv` names are taken, else the first.
- The model is fitted: threshold, slope and resistance of a transistor to its resistances and its transconductance, its capacitances to the charge of
  its gate; a diode to three points of its curve; a regulator to its regulation and its dropout. The bench in `test/` measures it again and
  holds it against the table.
- Pads come from the maker's land pattern; without one the compiler works them out from the drawing of the case. An angle for the assembler has
  no word behind it until somebody has looked (`cpl`).
- A package that was written by hand is never overwritten.

Another family is a file beside `tools/parts/diode.py` with two functions, `build` for one order number and `bench` for the test.
The page that lies in [tools/parts](../tools/parts) has the work step by step, and which tables still wait.

## Pins

**`pin <pads..> NAME <kind> <attributes..>`**; several pads may carry one pin. Kinds: `power-in`, `power-out`, `ground`, `input`, `output`,
`bidir` (also an output that lets go while its chip is not selected), `open-drain`, `analog`, `passive`, `no-connect`. Attributes:

- `supply VDD`: the pin that powers this one. Whatever reads a level needs it, or `vih` and `vil` in volts, but for an `open-drain` pin
  that belongs to no `port`
- `vih 0.7`, `vih 1.4V`, `vih 0.22 0.956V`: level that surely is high, as share of the supply, fixed, or both added; `vil` alike
- `against GND2`: the ground pin that all volts at this pin count from, and where the diode below it leads. Without it that is the first
  ground of the part that is wired. For a part that stands on two of them, as an isolator does
- `operating 3V..3.6V`: recommended voltage; of `power-out`, `output` and `bidir` what it gives. `operating 3V..4.2V per cells`
  multiplies it by a parameter
- `absolute -0.3V..6V`: absolute maximum against ground
- `over-supply 0.3V`: the same above its supply. Up to 1 V it says that a diode leads from the pin to that supply; a pin that may stand
  higher, as that of a charge pump, has none in the simulation. `clamp-max 4mA`: what the diodes bear for good, 5 mA if omitted

- `drive 40ohm`, `pull 45k`: resistance of the output, of the internal pull
- `max 20mA`: what it may deliver; of `power-in` what it survives
- `draws 12mA`: of `power-in`, the most the part takes at work, without what its outputs deliver
- `leakage 1uA`: flows into it at most. The gate of a transistor leaks nothing in the simulation: the worst case is that it keeps its charge
- `capacitance 5pF`: adds to its net
- `resolution 7.8uV`: smallest difference that the part tells there, for whatever tells less than 100 uV apart: one step of a converter at
  its largest gain, or its noise if that is more. Without it a net counts as settled at 10 uV. The solver goes down to a tenth, not below 1 nV

- `rests low`, `rests high`: of an `input` that switches a driver on and that the part does not hold: where it keeps still (C029)
- `off-while OE high`: of an output: the pin and the level at which it lets go, so that another may drive the same line (C007)
- `required`: must be wired even though nothing drives it
- `optional`: may stay open, says its maker; not with `required`, `ground` or `no-connect`
- `thermistor "on ground it charges however cold the cell is"`: where a charger looks for the thermistor of its cell, and what it does
  without one
- `inside`: of a connector, ends in its housing; `fab` sends no spark there and mixes up no wires

`cell io { supply VDD; vih 0.7; .. }` names a set of attributes for `pin 5 PA1 bidir cell io`. **`through A B`** lets the part stand in a
chain, entered at A and left at B.

## Interfaces

**`port NAME I2C { role PIN; .. }`** joins pins to an interface; docs/LANGUAGE.md, "Interfaces", lists the kinds with their roles. Roles are
named as the controller sees them: `tx` goes to `tx` of the chip, whatever the pin is called. An I2C port states `address`, the highest
clock `max` and a `pull-up` that the part brings along.

A port of one role is wired like a pin: `port data PWM { out DIN }` takes `mcu.pwm(strip) -- lamp.data`, also through a resistor, and no
other function straight. The `shaft` pin of a part that is soldered has a number of its own and no pad.

## Parts beside the board

**`off-board`** is delivered with the device and wired, but not soldered to its board: a motor, a servo, a battery, a cable, a bearing. It
stands in the device, not in `harness`, without footprint and place. Its `source` needs a `supplier`. Wire it to the nets of its connector,
or to holes of `class test-point`: then `order.md` tells whoever builds the device to solder its leads, and of a `class battery` how to do that without a fire.

```
part Motor {
    class motor
    off-board
    mass 17.5g                             // any part may say it
    forgets "registers 40 to 55; ..."      // what a part with settings no longer knows after its supply was gone, and which document says so
    assumes "its wake-up time is an estimate"   // any part, a sentence each: what its model leaves out, which number no document has
    plug "PHR-2"                           // housing at its leads; at a connector the one that goes in (C068)
    // plug "5264-3P" SIGNAL VCC GND       // and the pins at its contacts, counted from pad 1 of the socket, `empty` for none (C082)
    // plug "PHR-2" PLUS MINUS varies "others have plus on contact 2"   // nobody can count on it: the check says to measure
    source { maker "Works"; mpn "M-130"; supplier "Motor shop"; price 1.20USD; .. }
    ..
}
```

## Parameters and catalogs

One part stands for a series:

```
part Res {
    class resistor
    param value resistance
    param tolerance ratio 1%
    catalog "resistors.csv"
    ..
}
```

`param NAME TYPE [at-least] [default] ["what it does, for nihilo explain"]`. Types: `resistance capacitance inductance voltage current power
frequency time length temperature ratio baud number text`. `at-least` accepts larger values. The first `param` is the value in parts list
and drawing, unless `source` names one product. `Res(1k)` is `Res(value: 1k)`.

The catalog is CSV. Columns are parameters, any of `mpn maker lcsc supplier usd basic footprint lifecycle datasheet as_of cpl` (`90deg`,
`90deg seen`, `90deg alike`), and what `model`, `behavior` and other statements use; one that nothing uses is a mistake. Prices are `0.0012` or
`100:0.0012 1000:0.0009`. `#` begins a comment. An empty cell means that the document says nothing.
Every row is checked, also those that nobody uses. `basic` is 1 for what is stocked on the assembly line. docs/LANGUAGE.md, "Parts of a
series", says which row a device gets, and how firmware and driver find a parameter in `board.h`.

A column may stand for a number in `pin`, `cell`, `rating`, `need`, `body` and `mass`, so parts of a family with the same pins are one package:

```
part Mosfet {
    catalog "mosfets.csv"       # mpn,vds,vgs,id,height,..
    pin 1 G input absolute vgs             // a cell may be a range: -12V..12V
    pin 3 D passive max id
    rating { volts vds; amps id }
    body 2.9mm x 1.3mm x height
    ..
}
```

What only the simulated part can be, such as an older revision, is a `stimulus`.

Parameters that the search behind a stop reads, or columns of these names; several sets are parted by `;`. Take them from the truth table
of the datasheet: J020 and J021 rest on them.

- `stops text "pressed"`: this part is an emergency stop, pressed by that stimulus; without a promise for it `check` says J039
- `low-while-low text "Y: A B"`: holds its output `Y` low while `A` or `B` is low
- `inverts text "Y: A"`: `Y` is always the opposite of `A`
- `open-while-low text "VIN VOUT: ON"`: nothing flows between the two while `ON` is low, but through the diodes of its model
- `open-while-high text "VIN VOUT: EN"`: the same while `EN` is high
- `keeps-apart text "GHA GLA; GHB GLB: MODE DVDD"`: the chip never has `GHA` and `GLA` high together, whatever its inputs have, and so
  never opens an N channel at each of them at once; nor `GHB` and `GLB`, unless `MODE` is joined with `DVDD`. Only where its datasheet
  promises that: two drivers in one case do not
- `contacts text "COM NO: COIL1 COIL2"`: joins the two only while there is a voltage between the coil's ends
- `releases voltage 2.4V`: coil voltage below which these contacts have surely opened; 0.1 V if omitted
- `pumps text "VCP: VM CPL CPH"`: lifts `VCP` above `VM` by a pump of its own, with capacitors from `VCP` to `VM` and from `CPL` to `CPH`;
  several outputs: `VCAP GATE: VS`
- `pumps-by voltage 13.5V`: by how much at most, the absolute maximum of `VCP` above `VM`; `pumps` needs it

## Model

**`model { .. }`** has circuit elements between pins or freely named inner nodes. A value is a number, a parameter, a column, or a stimulus of
the part, which it then follows.

```
model {
    resistor coil P m ohms 16ohm
    inductor l m N henries 1mH
}
```

`only PARAM` at the end of an element: with 0 for this parameter of the part it is not in the circuit, so a board that does not ask for it does
not pay for solving it. `Stm32g431cb(amplifiers: 1)` has its amplifiers in the circuit.

Elements with their terminals and parameters; `=` gives the default:

- `resistor` a b: `ohms`, `tc=0` per °C
- `capacitor` a b: `farads`, `esr=0`; `v_half=0`: voltage that leaves half of the capacitance, 0 for constant; `floor=0`: share that stays
  at any voltage, `v_half` then halves the rest
- `inductor` a b: `henries`, `dcr=0`
- `diode` anode cathode: `is`, `n=1`, `rs=0`, `cj=0`, `bv=0` (none), `rbv=1`, `tc_v=-2mV` for each kelvin; one that stands for an ideal diode, with `n`
  far below 1, has not that much to lose and needs `tc_v 0`
- `nmos`, `pmos` drain gate source: `vto`, `kp`, `lambda=0`, `rds=0`, `cgs=0`, `cgd=0`, `cds=0`, `body_is=1e-12`, `body_n=1`, `body_rs=0.01`
- `npn`, `pnp` collector base emitter: `is`, `bf`, `br=1`, `vaf=0` (none), `rb=0`, `cbe=0`, `cbc=0`, `tc_v=-2mV`

- `ldo` in out gnd enable: `volts`, `dropout_ohms`, `dropout_volts=0`, `limit`, `short=0`: limit into a short, 0 for no foldback; `iq=0`,
  `en_volts=0` (works from 1 V on `in`), `out_ohms=0.02`, `line=0.001`, `soft_start=0`
- `switch` a b: `ron=0.05`, `roff=1e9`, `closed=0`, `limit=0` (none), either way; `arc=0`: a contact of metal that opens with more than 0.4 A
  goes on conducting at 12 V and, as its gap grows, at up to so many volts. A relay has here the direct voltage that its sheet lets it switch
- `supply` plus minus: `volts`, `ohms=0.1`
- `load` plus minus: `amps`, `volts_min=1`
- `battery` plus minus: `v0 v20 v40 v60 v80 v100` without load at this charge in percent, `ohms`, `r1=0` and `c1=0` in parallel behind them,
  `coulombs`, `charge=1`: share at the start, `charging=1`: with 0 it takes no current. The plus comes out at a `power-out` pin

- `opamp` plus minus out vcc vee: `gain=1e5`, `gbw`, `slew=0` in V/s (no limit), `vos=0`, `ib=0`, `ohms=10` of the output, `low=0` and `high=0`:
  how far it stays from vee and vcc, `amps=0` (what `ohms` allows), `iq=0`
- `sense` plus minus out ref vcc vee: the same, `gain` required; `gbw` is its bandwidth times `gain`; `out` is measured from `ref`

- `bridge` high mid low: `duty=0`, `hertz`, `ron_high`, `ron_low`, `vf=0.8` of the body diodes at 1 A, `dead=0` in seconds, `on=1`: with 0 both
  switches are open
- `pmsm` u v w: `ohms`, `henries` from terminal to star point, `kt` in N m for each ampere of amplitude in the phases, `poles`, twice the pairs
- `dcmotor` a b: `ohms`, `henries`, `kt` in N m/A, which is V s/rad. A motor turns the pin of `port NAME shaft { shaft PIN }`; its model says
  with `nh_inertia` what that weighs, `param inertia` at the shaft or `param rotor` before `param gear` says it to `check`, attacks and `motion`.
  A joint of a machine that runs into its stop goes up to some hundredths of a degree past it: a model that compares `nh_angle` with the angle
  of a stop leaves that much room.

**`fails r open 59%, half 18% "document"`** says how an element breaks, with its share if a document gives one; ways that it does not name do
not exist. `fails stuck at 1 "its contacts weld"` is for a stimulus of a harness part, which without `fails` never breaks. The ways are
those of `exclude` in docs/LANGUAGE.md, "When a part breaks".

## Stimuli

**`stimulus NAME START MIN..MAX [bench MIN..MAX] [[passing] [instrument] | differs] [aside] "what it means" [ask "what" "the same in Chinese" within
ERROR] [hand "what a person does" "the same in Chinese"]`** is what the world does to the part, or how pieces differ. Scenarios set it; the red
team turns it to both ends of the range, a sensor for a while, any other part from first to last, and the device has to keep its promises.

- The range is that of the world, not of a good day: a supply goes down to 0 V, a sensor that can be turned round has `-5V..5V`. Beyond it
  nothing is tried (`R007`).
- START is a number or a `param` above it: `stimulus level volts 0V..100V` begins at 24 V in `Adapter(24V)`.
- `connected` on a harness part is a plug, pulled and put back. `turned` on a cell: what comes out of it the wrong way round, the full
  voltage if omitted. Where a package says neither, the red team makes both wires change places, with all that the part has inside.
- `turned` on a part of `class switch` whose range begins below 0 is a knob without an end, in detents from where it stood at first: after an
  attack the red team lets a scenario begin from another place of it as well, for a device that starts again counts from there (`R004`).

- `passing`: somebody in the harness does it now and then and undoes it; afterwards the device works again. So is an `off-board` battery.
- `instrument`: set on an instrument of the harness; the red team turns it between the values that scenarios set (`R018`). A short that it
  makes is `passing instrument`. An `off-board` part may say `instrument aside` of a state in which a test finds it, such as a motor that has run for minutes.
- `differs`: what a sensor, battery or harness part was made with, `stimulus slot 0.5 0.4..0.6 differs "share of the disc that is cut out"`. All
  promises hold with each end, also mixed by `tolerance`. Not for a temperature, a load or a hand, whose change passes (`R014`); other parts
  need no such word.

- One called `noise`, or whose name ends in `-noise`, is how much of the scatter that the datasheet tells there is: 0 is none. A model that throws dice for a
  measured value needs one: `nihilo small` compares numbers with all of them at 0.
- `aside`: neither a hand nor the weather does it to a finished device, `stimulus hours 0 0..1 aside "1: hours go by"`. The page of `nihilo view --page`
  has it, like those with `instrument` or `differs`, under what else may be different, and not among what one does. Nothing else changes.
- `bench 100..1000`: what there is where boards are tested, `stimulus lux 0 0..65535 bench 100..1000 "light on it"`; of what pieces differ in,
  all that the maker calls good. If omitted, the whole range, or the start value if a scenario changes the stimulus (`Q010`).
- `ask`: what a person at the bench can measure, such as the warmth of the air. `test.py` asks once and holds every number against the
  answer; `within` is how far that may be from what the part gets. Parts that ask for the same name share it, and so do all that ask in
  degrees.
- `hand "Hold the magnet {} away." "把磁铁放在 {} 外。"`: what the operator reads when a scenario sets it, with the value for `{}`. Without it
  the test ends there (`Q011`).

## Behaviour and drivers

**`behavior "file.c"`** adds in C, against `nh_model.h`, what elements cannot express. Sine, exponential, power and the like come from `nh_math.h`
(`nh_sin`, `nh_exp`, `nh_pow`): those of the system end in other digits on another one. `lines` in its block: the model does nothing with a text
before the end of the line (S030). The model of a converter calls `nh_converted` with the pin, the number that it told and the highest
that it can tell, and hands on to the firmware what comes back: `nihilo small` compares those, and allows a number in a text to be another one only behind one that was told. `nh_converted_from` is the same for a number with a sign. Where the last bits are noise it leaves them out, as `nh_converted_within` does: two simulations agree
in volts, not in noise. A model that waits for a voltage asks with
`nh_call_when` to be told, and looks itself only where the answer is false: looking every few microseconds is most of the work of a small form. `long` has 32 bits on Windows: take `int64_t`. **`tells temperature`**: the model calls `nh_tell(p,
NH_TEMPERATURE, celsius)` whenever it knows how warm the part is.

**`driver`** lists C files that are compiled into every firmware with this part, and headers that firmware includes; other headers lie beside it
unnamed. A device that needs only the driver of a button on another board says `use switch/ts1187a` and includes the header. A library is a
package without parts, `driver "foc.h" "foc.c"` beside `package` and `brief`; whoever has it behind `use`, also through another package, gets
the files.

Both may name a file of a package behind `use`: `behavior "switch/ts1187a/contact.c" { symbol button }`, `driver "switch/ts1187a/button.c"
"switch/ts1187a/button.h"`. The model then expects the names of pins, elements and stimuli of its own part. A chip that is a table of registers
says `use model/regmap`, brings `registers.csv` and has `#include "model/regmap/regmap.h"`, see `sensor/tmp117`.

## Microcontrollers

**`mcu { .. }`** makes the part a processor: `isa rv32ec; flash 16KiB at 0x0; ram 2KiB at 0x20000000; startup "a.c" "b.c"; linker-script
"x.ld"; include "fw"; cflags "-Os"; program "tool flash {image}" "programmer"`, the command that flashes a finished board and what to buy for
it. `isa` is `rv32i` or `rv32e` with extensions, `cortex-m0plus`, `cortex-m3`, or `cortex-m4` or `cortex-m33` with floating point. Of these four, start-up
code includes `cortex.h` and the linker script ends with `INCLUDE cortex.ld`; both say what to add.

- `startup` may name files of a package behind `use`, for chips that share drivers: `mcu/rp2040` starts with some of `mcu/rp2350`. What such a
  file includes with `<..>` comes from the directory `include` of the chip that is built for, what it includes with `".."` from beside it.
- the linker gets the files of the program behind the drivers, as `program-000.o`, `program-001.o` and so on. A linker script that puts the drivers
  first, then the constants of the program, then its code and `main()` last leaves everything else where it was when `main()` grows, and what has not
  moved is not translated again. `cortex.ld` does so.
- `ram-script "fw/x-ram.ld"`: the linker script of a program that lies in the RAM alone, which `memory = "ram"` in `nihilo.toml` asks for. `ram-program` is for it what `program` is for the flash. A command of OpenOCD has `{{image}}` in it: its braces hold a path with blanks together. The
  model finds where it begins in `nh_firmware.loaded_base`.
- `rom-loader 0x410 19968B at 0x20000200`: the maker has put a boot loader into the chip that takes such a program through a serial port as ST's application
  note AN3155 says. The first number is the chip in its answer to Get ID, then comes the RAM into which it
  writes: the rest it needs itself.
  `nihilo dev --device PORT --load` speaks to it.
- `uf2 3834380118`: the number of the family in a UF2 file, for chips that appear as a drive. `nihilo firmware` then writes one.
- `native`: start-up code and drivers can also be compiled for the computer that plays the device, where a call takes the time that it has on
  the chip. `nh_native.h` says what the package defines for it. The small form of a device with a bridge is made so.
- `window 10KiB at 0x10000000 of 0x20005800`: the 10 KiB from `0x10000000` on are those from `0x20005800` on.
- `data-ram 64KiB at 0x10000000`: a second RAM without code; `nh_soc.ram` has its bytes behind those of `ram`.
- `mapped 64KiB`: what stands at the addresses of the flash is chosen by the program, in pages of this size. The model keeps the table and
  hands it to the core (`nh_core_maps()`, `nh_cpu.h`).
- `rewritable 8KiB`: flash that the program may change, in pages of 1 KiB, behind its image, where the image is erased, and in the partitions for data of an image of ESP-IDF: what the drivers need.
- `cache 1KiB line 32 ways 32` between flash and core: size, bytes of a line, places for a line. The line used least recently makes room, with
  `oldest-first` at the end the one that came first. `data-cache 256B line 32 ways 8`: another one for what a program reads. The model says what
  a missing line costs (`nh_core_cache()`, `nh_core_data_cache()`, `nh_cpu.h`).

`cycles load 1 load-use 1 store 1 unit-load 4 unit-store 5 jump 2 branch 3 multiply-high 5 divide 3 divisor-zeros 1 unaligned 1 across 1
jump-use 1 fence 4 csr 4`: what instructions of a RISC-V core take, measured or from its manual.

- `load`, `store` in RAM; `unit-load`, `unit-store` at a register of the chip; `branch` if taken; `csr` but for `mscratch`, which takes 1.
- On top: `load-use` if the next instruction needs what was read; `divisor-zeros` for each leading zero bit of the divisor; `unaligned` if a
  load or store reaches into a second word; `across` if a jump, taken branch or return goes to an instruction of 4 bytes in the middle of a
  word; `jump-use` if the instruction before a jump writes its register.
- `bus 262144KiB at 0x40000000 load 4 store 5`, a line of its own beside `cycles`, and for cores of Arm too: all that a load and a store take at
  the units with these addresses. The first line that has an address counts; without one it is `unit-load` and `unit-store`, or what RAM takes.
- Not said: 2 for load and store, 3 for a jump or taken branch, else 1. Without `unaligned` such an access raises an exception.

**`function`** lists what a microcontroller can do on which pins:

```
function pwm out {
    map PD2 TIM1 channel 1 { remap TIM1 0 }
    map PC6 TIM1 channel 1 { remap TIM1 1 }
}
```

Where each role has its own choice, the best first; `any` stands for the pins of `function out`:

```
function uart tx rx {
    map USART1 { tx PA9 PB6; rx PA10 PB7 }
}
function i2c sda scl {
    map SOFT1 { sda any; scl any }
}
function out pin { map { pin PB2 PB1 PA0 } }
```

Two functions coexist if they use different pins, claim different channels, and agree on every `remap` field both mention. `attr complementary
1` in the block of a `map` hands anything else to the firmware, here the inverted output of a timer. `attr line-by-number 1` at the map of
`function in` says that pins whose names end in the same number share one line that wakes the chip: inputs then get pins of different numbers
as long as there are some. `function adc in against VDDA { .. }`
names the pin whose voltage a converter compares with (C069).

## Demands and ratings

**`need`** states what the datasheet demands around the part:

- `decoupling PIN 100nF within 3mm`, between two pins `decoupling CP to CN 100nF`. Behind the value: `at-most 10uF` for all capacitors between
  the two ends, `esr 5mohm..200mohm` with which it does not swing, `volts 16V`, the rating asked for, twice the voltage of its nets if omitted
- `pull-up PIN 10k`, `pull-down PIN 10k`; `tie TEST GND`, straight or through a resistor; `access PIN`, a contact to reach it
- `series DP none`: the line from this pin to the plug has no resistor, bead or coil in it, only guards against sparks, chokes for both wires
  of a pair and switches of chips; `series USB_DP 22ohm..33ohm`: it has so much. A pin with `usbfs` among others counts while it is that (C085)
- `load X1 X2 12pF`: of a crystal, the capacitance at which it swings at its frequency
- `crystal XI XO hse`, with `param hse frequency 0Hz`: once `hse: 8MHz` is given, the pins need such a crystal and take no function

- `idle A B 200mV`: while nobody sends, resistors hold the first so far above the second; judged in a machine
- `polarity PLUS MINUS 1V`: the first is never more than 1 V below the second; without a number never below
- `least-load VOUT 10mA`: a regulator whose voltage climbs with less; `most-load OUT 100pF by INN`: an amplifier that rings with more as a
  follower, INN being its inverting input (C079)
- `diode GND to SW under VIN`: of a step-down converter whose second switch is a diode outside, which blocks what `VIN` gets; `diode SW`: of a
  step-up converter, from there to its output (C074)
- `limit IN OUT by ISET 5.1kV..8.5kV`: the resistor at ISET limits what goes from IN to OUT to so many volts divided by its ohms (C024)
- `magnet 30..90 deep 0.459mm circle 1mm`: the field in mT that a chip needs from the magnet of a shaft above it, how far below the top of its
  case, and upright on a circle around its middle; without `circle` in the plane of the chip (C076)

**`rating`** holds what the part survives:

- `watts volts amps peak-amps`; `surge 8.3ms`: `peak-amps` of a rectifier holds for half a sine wave so long (S003)
- `theta-ja 180C/W`; `theta-jb 0.8C/W`: from the chip to the copper below the pads, or theta-JC of a die pad that is soldered down
- `junction -40C..125C`: the hottest place inside, of a chip or of a winding; `ambient -40C..85C`: the air around it, of a resistor, a capacitor, a
  coil and a connector the part itself; `charge-ambient 0C..45C` for charging a cell
- `esd-hbm 2kV`: a charged person touches the bare part; `esd-contact 8kV`: a protected contact, IEC 61000-4-2
- `esd-bus 12kV`: the same discharge into the pins of a transceiver for wires that lead outside, those that may go below -1 V: they bear it
  themselves and protect nothing beside them
- `standoff 5V`: of a surge clamp, the highest voltage at which it does nothing
- `gate 20V`: how far a gate may stand from its source, either way (C073, S003); `base 6V`: how far the base of a bipolar transistor may be
  pulled backwards against its emitter (S003)
- `hot 1.5`: of a field-effect transistor, how many times its resistance at 25 °C it has at 125 °C, from the table or the normalized curve
- `leaks 0.22uA..40uA`: what a typical diode lets through backwards at some 5 V, at 25 °C and at 100 °C (C072)
- `wires 0.32mm2..2.1mm2`: copper that the contacts of a connector or its plug hold (J001)
- `twin 0.5mm2`: a contact holds two wires together, each no thicker than this, as an RS-485 line needs that goes from board to board (J001)

## Where to buy it

**`source`** is as in the example; `lifecycle` is `active`, `not-recommended` or `obsolete`. For the assembly line:

- `basic` stands on it already, `standard-only` needs the dearer line, `by-hand` is soldered afterwards.
- `cpl ANGLE [at X Y] [seen|alike|guessed]`, needed by all others with an `lcsc` number: how far the assembler's drawing has to be turned,
  counter-clockwise from above, to lie on this footprint, and where its middle is then. Pin 1 at the upper left here and at the lower left there
  is `270deg`. `seen`: somebody found this very number right in the assembler's preview; `alike`: one that is drawn alike;
  `guessed`: nobody has looked at its drawing, and most parts in such a case have this angle.
- `look-for "..."` tells what a mistake looks like in the preview, `bake` has the part dried before soldering, `fitting "..."` says what to mind
  when soldering by hand.
- `handling once last no-wash leave-cover`, any of them, tells whoever solders and cleans the board what the part does not bear: more than one
  pass through the oven; any but the last pass, if its maker only advises that; water, cleaning agents and ultrasound; that its cover or
  membrane is taken off or gets wet. C046 watches over the first two.

`accessory 2 "what it is" { .. }`, beside `source` and in its words, has to be bought along with the part.

`mate "housing XHP-3" { .. }` of a connector, in the same words, is what the end of a cable gets that goes into it, and
`mate each "contact SXH-001T-P0.6" { .. }` what each wire gets there. They are bought for the cables of a machine and for no board alone. If the plug is an
`accessory` already, `plug` with its number is enough: the machine then counts it once.

## Footprints

Millimetres, y up, seen from above:

```
footprint "0603" {
    pad 1 roundrect 0.8mm x 0.95mm at -0.825mm 0mm
    pad 2 roundrect 0.8mm x 0.95mm at 0.825mm 0mm
}
footprint "USB-C" {
    pad A4 smd rect 0.6mm x 1.45mm at -2.4mm 4.04mm
    pad S1 tht oval 1mm x 2.1mm at -4.32mm 3.1mm drill 0.6mm x 1.7mm
    hole 0.65mm at -2.89mm 2.6mm           // unplated; a slot: `hole 1mm x 2mm at 0mm 0mm`
    edge bottom 3.65mm                     // the board ends here
    keepout 6mm x 2mm at 0mm 0mm vias      // no vias here
    keepout 6mm x 9mm at 0mm 20mm through  // no copper on any layer and no part: for an antenna
    courtyard 11mm x 8mm at 0mm 1.5mm      // room it needs on the board
    silk -4mm -2mm to 4mm -2mm             // 0.15 mm wide, or `width 0.2mm`
    pin1 -3mm 5mm                          // a dot beside pin 1 or the cathode
    body 9mm x 7.3mm x 3.2mm leads 1mm     // where it differs from the part's
}
```

- A pad is `rect`, `roundrect`, `oval` or `circle` with one diameter, `circle 1.7mm at ..`. `no-paste` at its end: no solder paste.
- `keepout` without a word clears the side of the part and the layers inside, not the other side.
- Without `courtyard` it is pads and body with half of the board's `part-gap` around. Below a body 0.5 mm or more above the board flat parts may
  stand, and each unplated hole takes only its own room.
- A bracket that nothing is wired to has no pins and a footprint of holes only.
- `footprint "SOIC-8"` without a block takes the one that stands beside the parts of this package or of one behind `use`.

Rows and grids, counted counter-clockwise from the upper left:

- `dual 20 pitch 0.65mm span S lead T x W`: two rows
- `quad 48 pitch 0.5mm span S lead T x W`: four; not square: `quad 12 x 7 .. span 5mm x 3.5mm`, pins at the left and bottom, spans across and up
- `sot 5 pitch 0.95mm span S lead T x W`: three left, two right; `sot 3`: two and one
- `sot 4 pitch 2.3mm span S lead T x W tab 2.9mm..3.1mm`: all but the last left, that one wide on the right
- `grid 8 x 6 pitch 0.5mm pad 0.25mm without A1 B2`: round pads in columns and rows, `A1` at the upper left

`span`, `lead` and `tab` stand in the drawing of the case with tolerances: `5.8mm..6.2mm` from end to end of opposite leads, `0.4mm..1.27mm x
0.31mm..0.51mm` for length on the board and width. The pads follow from IPC-7351, density level N. `flat` instead of `lead`: leads that end with
the case, as of a QFN. Prefer the land pattern of the datasheet: `pad 1.5mm x 0.4mm` instead of `lead` is the pad, and `span` then runs between
centres of pads. Another shape than `roundrect` stands at the end.

`thermal 49 5.2mm x 5.2mm vias` is the pad below the case: paste through windows that cover 60% of it, one for some 1.6 mm, and plated holes of
0.3 mm where the gaps cross, covered on the other side. In full: `thermal 49 5.2mm x 5.2mm at 0mm 0mm paste 3 x 3 cover 50% vias 4 x 4 pitch 1mm
drill 0.2mm`.

## Mechanics

**`body W x D x H [at x y z] [leads L] [color "#rrggbb"]`**: z is the gap to the board, where lower parts may stand; `leads` is how far wires reach
down from the surface it stands on, required for plated holes.

**`opening plug|window|button|shaft|light|vent|sound W x H [at x y z]`** is what the case leaves open, z above the surface that the part stands on.

- That of a `plug` is in the wall, z its middle. `plugged 9.6mm` at its end: how far the plug stands out from there, for the size that `fab` gives.
- All others are in the lid, z the height of what lies below; no higher part may stand there. `button`, `shaft`, `light` and `sound` are round,
  as wide as the smaller of W and H.
- `button` is pressed: where it lies deeper than 1 mm a cap is printed that reaches down to it. `shaft` is for what is turned, an encoder or a
  potentiometer: a hole and no cap, z the tip of the shaft, which has to end outside (`M001`) and counts in the size of the device. W is the widest of
  shaft and bush and 0.25 mm of air all round: `opening shaft 7.5mm x 7.5mm at 0mm 0mm 24.5mm`.
- A `footprint` with a `body` of its own may have openings of its own beside it, which then hold in place of those of the part: one for each length of a shaft.
- A sensor, display, lamp, switch or sounder without one says why: `// No opening: ..`. The case closes over it without a word.

**`lens`** is what a camera sees, in the axes of its part:

```
lens {
    at 0mm 2.47mm 6.98mm            // the glass, z above the surface that the part stands on
    looks z up y                    // out of that surface, the upper edge of the picture at +y; `back x` is the other way along x
    view 66deg x 41deg              // the whole picture across and up, as its maker says; not the diagonal
    pixels 4608 x 2592              // of the whole picture
    mode 1920 x 1080 at 50Hz        // pictures a second; the first one is for whoever does not ask
    mode 640 x 480 at 120Hz view 50deg x 38deg  // if the document says what is left of the whole
    sharp 100mm..                   // may be left out
    light 16lxs noise 0.98% gain ..16 // may be left out: then its pictures are as clean and as bright as the page
}
```

`light 16lxs`: so much light for so long, on something white, fills its pixels at gain 1. `noise` is by how much such a pixel then scatters, as a share of full: it grows with the root of the light and of the gain, whose highest stands behind `gain`. Makers rarely
publish them; for a camera of the Raspberry Pi they stand in the tuning files of libcamera, and EMVA 1288 calls them saturation capacity and responsivity: a full pixel of 10500 electrons scatters by 1 / 10500^0.5.

`check` holds the window of the part and the solids of the link that carries it against it (C083, M021). The pictures go over the wire of `nihilo dev` ([DEV.md](DEV.md), "Cameras").

**`screen 128 x 64`** in a part of `class display`: its pixels, across and then up, as one reads it, by its datasheet and as the `frame` of its
model gives them. It may be left out; whoever holds a picture against the display is then told only when it runs that the sizes differ.

**`mount { hole collar 22mm depth 2mm; hole screws 3.2mm through grid 2 x 2 by 16mm x 19mm }`** is what a solid must look like where the part sits:
holes and forms as in docs/LANGUAGE.md, "Parts that carry load", without `in`, seen from outside, the middle of the part at 0 0, z out of the material.
