# Forms for the families that are new in the second list

Each section is written as those of [../forms.md](../forms.md) and belongs behind its last one: `facts.py` reads a family from there, and needs
nothing else (see [README.md](README.md)). Rules, blocks and files are those of sections 1 to 9. For these eight families as well:

- A number that follows from the document's own key to its order numbers is known, although it is nowhere printed in full.
- A range inside one cell, `200-340`, is `least` and `most`.
- Is the same thing printed for good and for a moment, the line for good is the one.
- A part with two wires, or with one row of pins, in `case.csv`: `pitch` is the way between the wires, `body_across` the thickness and
  `body_along` the length or the diameter of a disc, `height` what stands above the board, `span` is `-`. The hole that the document
  advises stands in `notes.md`.

### shunt

Resistors for measuring a current. Pins `A`, `B`, `passive`; with contacts of their own for the measurement `I1`, `I2` for the current and
`S1`, `S2` for the voltage, `S1` beside `I1`. `differs` names the resistance.

| limit | which number |
|---|---|
| watts | rated power, for the resistance of your number; what holds up to a temperature of the terminals or of the case counts here as well, and `rated_where` says which it is |
| amps | highest lasting current, if printed as a number; not reckoned from the power |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| resistance | ohm | | nominal value of this number |
| tolerance | % | | both ends, for this number |
| drift | ppm/C | | temperature coefficient of the whole part with its terminals, for this resistance, both ends; not that of the alloy |
| rated_temperature | C | | temperature up to which `watts` holds |
| rated_where | word: ambient terminal case | | of what that temperature is; the axis of the derating drawing may tell it |
| derating_end | C | curve 5% | temperature at which no power is left |
| theta | C/W | | thermal resistance inside, from the hot spot to the terminals, if printed |
| overload_watts | W | | power of the short-time overload: if it is printed as a factor, `5 x rated power`, multiply |
| overload_time | s | | for how long |
| pulse_energy | J | | energy of a single pulse, if printed as a number |
| inductance | H | | for your number, or both ends of what is printed for the series |
| thermal_voltage | V/C | | against copper |

### ntc

Thermistors that lose resistance as they get warm. Pins `A`, `B`, `passive`. One in a lug or on a wire has its tip as the body in `case.csv`,
and the wires as `leads_down`.

| limit | which number |
|---|---|
| watts | highest power at 25 °C |
| amps | highest current at 25 °C, if printed as a permissible one; not the one that warms it by 0.1 °C |
| volts | highest voltage across it, if printed |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| resistance | ohm | t | at the temperature for which it is named, 25 °C as a rule |
| tolerance | % | | of the resistance, both ends |
| beta | C | each between | B value, `K` in the document; `between=25C/50C` |
| beta_tolerance | % | | both ends, for the first line of `beta` |
| ratio | ohm, x | each t | from the table of resistance over temperature for your number or its curve: at -40, -20, 0, 25, 50, 75, 100, 125, 150, 200, 250 and 300 °C, as far as the table goes and prints the temperature. In ohms, or as R/R25, as printed. With several columns take the one of your tolerance. A document that only draws the curve, or has the table elsewhere, has one line with `t=-` |
| dissipation | W/C | | dissipation constant: power that warms it by one degree. In still air, if several are printed |
| time_constant | s | | thermal time constant, in air if several are printed |

### varistor

Metal-oxide varistors for direct voltage, discs and chips. Pins `A`, `B`, `passive`. `differs` names `standoff` and `clamp`.

| limit | which number |
|---|---|
| standoff | highest continuous **direct** voltage |
| peak-amps | highest surge current, 8/20 µs, once |
| watts | average power, if printed |
| ambient | operating temperature, without the part where the ratings fall |

| item | unit | at | which number |
|---|---|---|---|
| standoff_ac | V | | highest continuous alternating voltage, rms |
| varistor | V | it | voltage at the test current, 1 mA as a rule, both ends |
| clamp | V | each ipp | highest clamping voltage at the printed current, 8/20 µs |
| energy | J | pulse | highest energy, once: `pulse=2ms` or `pulse=10/1000us` |
| capacitance | F | f | |
| reverse | A | vr | leakage, if printed |
| curve | V | each i; curve 10% | upper limit of the voltage from the V/I drawing for your number: at 1 A, 10 A, 100 A and 1 kA, each that lies within the line or at its end |

### aluminium-capacitor

Aluminium capacitors with a wet electrolyte, with a polymer, or with both. Pins `PLUS`, `MINUS`, `passive`. Pad 1 is `PLUS`. A wired one has
`pitch` for the way between its wires, `body_across` and `body_along` for the diameter and `height` for the length; one that lies on the board
has the square of its base there, its diameter in `diameter`, the way over both terminals in `span`; the gap between the terminals is for
`notes.md`. A version against vibration has another case.

`differs` names all that a design needs, for every number but the first: `capacitance=220uF volts=50V esr=120mohm ripple=900mA`, and `life`
if it is another. Every line below is for its own number.

| limit | which number |
|---|---|
| volts | rated voltage, direct |
| ambient | category (operating) temperature, both ends |

| item | unit | at | which number |
|---|---|---|---|
| kind | word: electrolyte polymer hybrid | | |
| capacitance | F | | nominal |
| tolerance | % | | both ends |
| esr | ohm | f t | series resistance, or impedance at 100 kHz if that stands in its place, at 20 °C: the word used goes behind `;`. Without a word for it the number is the highest: `most`. So for the next two |
| esr_cold | ohm | f t | the same at the lowest temperature printed |
| loss | x, % | f | dissipation factor, tan δ, at 20 °C, for this voltage |
| ripple | A | f t | permissible ripple current, rms, at the frequency and temperature of the table; the highest frequency of the table |
| ripple_low | A | f t | the same at 100 or 120 Hz, only if it is printed in amperes |
| ripple_factor | x | each f | factors by which the ripple changes with the frequency, for this capacitance |
| leakage | A | after | as a number, at rated voltage; the formula `0.01 CV` is reckoned here, for your number |
| surge | V | | surge voltage |
| life | h | t | endurance with ripple at the highest temperature |
| diameter | mm | | of the can |
| vent | word: yes no | | the can of this number has a vent (pressure relief): often only the larger ones have |

### current-sense-amplifier: enable, chip

Amplifiers for the voltage across a shunt. Pins: shunt inputs `analog`, `IN+` and `IN-` as the document names them; output and reference
`analog`; supply `power-in`. A shunt inside the case has its ends as `passive`.

| limit | which number |
|---|---|
| amps | with a shunt inside: highest lasting current through it |

| item | unit | at | which number |
|---|---|---|---|
| amplifiers | x | | how many are in the case |
| output_kind | word: voltage current | | some give a current that a resistor turns into a voltage |
| gain | V/V, A/V | | of your number; `mA/V` or `uA/V` of one that gives a current |
| gain_error | % | | at 25 °C, or as printed, both ends |
| gain_drift | ppm/C | | |
| common_low | V | | lowest voltage at the inputs against ground at which it works |
| common_high | V | | the highest |
| sense_range | V | | difference between the inputs for which it is made; with a word for one direction `least` is 0; not the absolute rating |
| both_ways | word: yes no | | it measures current in both directions |
| offset | V | | input offset at 25 °C, at the input |
| offset_drift | V/C | | |
| common_rejection | dB | | |
| bias_current | A | | input bias current at one input, with no voltage across the shunt |
| bias_when_off | A | | the same while the supply is absent, if printed |
| bandwidth | Hz | | -3 dB, for your gain |
| slew | V/s | | |
| settling | s | | first line |
| swing_low | V | rl | lowest output, above ground |
| swing_high | V | rl | highest output below the supply, without sign |
| shunt_ohms | ohm | | resistance of the shunt inside |
| noise | V | | density, `nV` for each root of a hertz, or as printed: say which behind `;` |
| rejection | dB | | power supply rejection, first line; printed as V/V behind `;` with `-` here |
| input_ohms | ohm | | resistors inside in front of the inputs, if printed: they decide the error of a filter |
| load_capacitance | F | | largest capacitor at the output |
| supply_current | A | | |
| startup_time | s | | |

### temperature-sensor: chip

Sensors that tell the temperature as a voltage. Those with a bus are not meant. Pins: supply `power-in`, output `analog`, inputs that choose
the slope `input`.

| limit | which number |
|---|---|
| amps | highest output current: recommended conditions, else the characteristics |

| item | unit | at | which number |
|---|---|---|---|
| slope | V/C | each range | for each line of the table that has most lines, wherever it stands, with its sign: `-10.9 mV/C`; `range=-40C..100C`, `range=-` if there is only one. With inputs that choose, the first is that of the lowest |
| at_zero | V | | output at 0 °C |
| at_room | V | | output at 25 °C |
| table | V | each t | from the table of output over temperature: at -50, -40, 0, 25, 50, 100, 125 and 150 °C, as far as it goes. With two columns, the one against which the accuracy is meant. A line with `t=-` without a table |
| error_room | C | | accuracy at 25 °C, both ends |
| error | C | range | accuracy over the widest range, both ends |
| measures | C | | range for which the output is meant |
| ground_shift | word: yes no | | it needs a resistor to a negative supply to go below 0 °C |
| load_regulation | V/A, C/A, ohm | | |
| line_regulation | V/V, C/V | | |
| load_capacitance | F | | largest capacitor straight at the output, a number in a table or a sentence |
| output_ohms | ohm | f | first line |
| supply_current | A | | |
| startup_time | s | | |
| time_constant | s | | thermal response in still air; else the first one printed, say which behind `;` |

### isolated-converter

Finished modules that carry power across an isolation. The numbers beside yours in section 2 are those with your input voltage. Pins as
printed in the table of pins: input `power-in` and its return `ground`, output `power-out` and its return `ground`: the two grounds keep
their names (`-Vin` and `-Vout`, or `GND` and `0V`). Holes without a pin are not pads.

| limit | which number |
|---|---|
| absolute | the input, for good; what is called a surge or has a time is for `notes.md` |
| operating | the input |
| amps | highest lasting output current, of the first output |
| ambient | operating temperature, without the part where the power falls |

| item | unit | at | which number |
|---|---|---|---|
| outputs | x | | |
| output_voltage | V | each output | nominal; `output=first`, `output=second` |
| regulated | word: yes no | | |
| accuracy | % | load curve 1% | output voltage, both ends, at full load; the numbers at the envelope of a drawing count |
| load_least | % | | load below which the data do not hold, in percent of the full one; an ampere value is reckoned |
| load_regulation | % | load | from the least to the full load |
| line_regulation | % | | unregulated: change of the output for each percent of the input, written as percent |
| efficiency | % | load | at full load and nominal input |
| free_current | A | | input current without a load |
| input_current | A | | at full load |
| drift | %/C | | output voltage over temperature |
| ripple | V | | peak to peak |
| frequency | Hz | | |
| load_capacitance | F | | largest capacitor at the output |
| short | word: lasting moment no | | how long it bears a short circuit |
| isolation | V | | test voltage for a minute; `;` says whether direct or alternating |
| isolation_ohms | ohm | | |
| isolation_capacitance | F | | |
| derating_start | C | | ambient temperature up to which it gives all its power |
| derating_end | C | curve 5% | where the line ends; `derating_left` is what is left there |
| derating_left | % | curve 5% | |
| case_rise | C | | how much warmer the case is than the air at full load |
| mass | g | | |

### photorelay

A light that closes a MOSFET switch across an isolation (solid state relays with MOSFET output). Pins: the light `A`, `K`, the switch `S1`,
`S2` with `S1` at the lower pad, all `passive`; one with two channels has the number of the channel behind, and pins of a common source are
`S`.

| limit | which number |
|---|---|
| max | A: forward current of the light, for good, of the maximum ratings |
| volts | highest voltage across the open switch, peak or direct |
| amps | highest lasting current through the switch, direct if it makes a difference, in the connection for both directions; the first table, not the one of a safety standard |
| peak-amps | for a moment, of the maximum ratings |
| ambient | operating temperature: recommended, else of the ratings |
| junction | |

| item | unit | at | which number |
|---|---|---|---|
| channels | x | | |
| contact | word: open closed | | without light |
| light_voltage | V | if | forward voltage of the light |
| light_reverse | V | | highest reverse voltage of the light |
| light_on | A | | light current that surely closes the switch: `most` |
| light_off | A | | light current at which it is surely open (`return current`): `least` |
| light_advised | A | | recommended light current |
| on_ohms | ohm | if | resistance of the closed switch, both directions, for good (`Continuous`), not for a moment |
| leakage | A | v | of the open switch |
| capacitance | F | | across the open switch |
| on_time | s | if | |
| off_time | s | if | |
| derating | A/C | | by how much `amps` falls for each degree above 25 °C |
| isolation | V | | test voltage for a minute, rms: `least`, wherever it stands |
| creepage | mm | | |
