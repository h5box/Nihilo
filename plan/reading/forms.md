# The forms

One directory for each part: `facts/<family>/<NAME>/`, named as [list.csv](list.csv) names them. Two people fill in the same form for the
same part without seeing each other, and a program holds the two side by side, number by number. So the right number is not the one that
seems most useful to you, but the one that this page names: another careful reader has to arrive at the same one. Where you would have
chosen otherwise, say so in `notes.md`.

Read sections 1 to 9 once, and then the section of the family in front of you. The program reads the tables of this file, too: an item that
stands here has to stand in your form. `facts.py next` writes the empty form for you.

## 1. Rules for every number

1. **Copy, do not compute.** Write what the document prints, in the unit that it prints: `0.6A` and `600mA` are the same to the program. No
   rounding, no adding, no converting from inches if millimetres stand beside them. A decimal comma becomes a point, and what parts the
   thousands goes: `10,000` is `10000`. The few places where you have to reckon say so.
2. **Look at the page as a picture**, not only at the text that a program takes out of the file. In many files that text has `m` for `µ`,
   `W` for `Ω`, no sign before a number, and columns that have slipped: 26.5 mΩ comes out as `26.5mW`, 250 µA as `250mA`. A number whose
   unit and column you have not seen on the page is not read. A drawing whose arrows bear no numbers was drawn by a program that lacks a
   font: take another one (PDFium, MuPDF, or Poppler with `poppler-data`).
3. **Where to look**, in this order; stop at the first place that has the number: the table that the item belongs to (absolute maximum
   ratings, recommended operating conditions, thermal data, characteristics); any other table; the table of order numbers and the drawing of
   the case; the text and its formulas; the first page. So a headline never wins against a table. A curve counts only for items marked
   `curve`.
4. **`least`, `typical`, `most`** are the columns MIN, TYP (or NOM) and MAX as they are printed. A number that stands alone goes to `most`
   if it says "max", "up to", "≤" or "less than", to `least` if it says "min", "at least", "≥" or "more than", else to `typical`. A
   tolerance or accuracy of `±2 %` is `-2` and `2` with `-` between them; before any other number the `±` is left out: `±25 µV` under MAX is
   `most` 25. A cell that spans several lines of a table holds for each of them, and so does the heading above them. A word stands in
   `typical`. A highest temperature (`junction_most`, `shutdown_release` apart) is a maximum and stands in `most`, also in a table with one column.
5. **`-` is what the document does not give.** Never guess, never take a number from another document or from a similar part. What is
   printed as a formula of another voltage (`VIO + 0.3 V`), as "internally limited" or as "see figure" is `-` as well, unless this page asks
   for it. An empty cell means that you have not looked yet, and the check says so.
   An item that asks `yes` or `no` is answered `no` when the document shows nothing of it: `-` is no answer there.
6. **Several lines for one item?** Strike out, in this order, until one is left:
   a. lines for another order number, case or version than yours;
   b. lines for other conditions than the item names;
   c. for `typical` the lines that are not at 25 °C; for `least` and `most` all but the one for the widest range of temperature. The
      three may thus come from two lines;
   d. of what is left, the first that is printed. A step that would strike out all of them is left out.
7. **Items marked `each`** want every line that the table prints, one below the other, told apart by the condition behind `each`; rule 6
   holds for each of them.
8. **`condition`** says at what the number was measured, in the names of this page: `vin=5V iout=600mA`, parted by blanks. A range is
   `vin=3V..5.5V`, one with a single end `iout=..1A`; `5 V ± 10 %` is `4.5V..5.5V`, `1.8 V ± 0.15 V` is `1.65V..1.95V`. What hangs on the output is written `vin=vout+1V`,
   whether the document calls it VOUT, VOUT(NOM) or VO. The names that the item asks for have to be there, `vin=-` if the document does not
   say; what stands above the table ("unless otherwise noted") says it, too. After `;` you may add words of your own; the program skips
   them.
9. **Signs.** Currents have none, whichever way they flow: of `-100` and `-65 µA` the larger amount is `most`, whatever its column says, and
   from `-250` to `250 mA` is `most` 250. Voltages have the sign that is printed. P-channel and PNP transistors are written without any
   sign, both voltages and currents: `-30 V` is `30V`, and `least` is the smaller amount.
10. **`page`** is the page of the file as a viewer counts it, the first one 1, whatever is printed at its foot. If all three numbers are
    `-`, so is the page.
11. **A misprint** is copied as it stands and told in `notes.md`.
12. **Your order number counts**: its case, its version, its range of temperature. What another version has is not asked. The document
    may print it without the letters for packing or plating at its end (`-7`, `TR`, `,115`, `(LF)(SN)`): it is still your part.
13. **Only numbers and names.** No sentence, table or drawing of the document goes into your files.
14. **From the family `shunt` on**, the eight at the end of this page, these hold as well:
    - A number that follows from the document's own key to its order numbers is known, although it is nowhere printed in full.
    - A range inside one cell, `200-340`, is `least` and `most`.
    - Is the same thing printed for good and for a moment, the line for good is the one.
    - A part with two wires, or with one row of pins, in `case.csv`: `pitch` is the way between the wires, `body_across` the thickness and
      `body_along` the length or the diameter of a disc, `height` what stands above the board, `span` is `-`. The hole that the document
      advises stands in `notes.md`.

Units: `V A W ohm F H Hz s m g C K N Nm Pa J S T G lm cd deg bit/s Ah Wh A2s rpm AWG mm2 C/W % ppm dB x`, with `p n u m k M G` before them
where that is usual (`mm nm uF kHz Mbit/s mNm mAh nC`), and quotients of them: `mV/A %/V ppm/C V/us mV/mT`. `C` is °C, but `nC` and `uC` are
charge. `G` alone is gauss, `xVCC` means "times the supply of this pin", `x` a plain number or factor. In `values.csv` and `case.csv` the
unit has a column of its own; in the other files and in `condition` it follows the number without a blank: `5.5V`, `-40C`, `193.4C/W`.

All files are CSV in UTF-8, cells parted by commas, a cell that holds a comma in `"`; lines that begin with `#` are skipped. `number` below
always means an orderable number, spelled as the list and the maker spell it.

## 2. `source.csv`: the document and what one can order

`item,value,case,ambient,packing,differs,page`

First one line each for `maker`, `title`, `document` (its number, `-` if none is printed), `revision` (letter or number, without the word before
it: of `Ver.1.1.A` and `V.10` it is `1.1.A` and `10`; Texas Instruments calls the first one `*`), `date` (as printed), `address`, `sha256` (of the file), `pages` (of the file). Only `value` and `page` are filled there; the page may be `-`. `address`
is the https address that gives the file.

If the datasheet does not draw the case and the maker has the drawing as a document of its own, that is a second document: add the lines
`title_b`, `document_b`, `revision_b`, `date_b`, `address_b`, `sha256_b`, `pages_b`, and write its pages as `B3`. Nothing else is taken from
a second document, unless the datasheet itself sends you there for a number.

Then one line `number` for each orderable number: those of the list, first and in its order, and every other one that the document prints in
full and that comes in one of the cases of those. Left out are numbers that you would have to put together from a key, and those that differ
from another one only in the plating of the leads (at Texas Instruments what ends in `.A`, `.B`, `E4`, `G4`). A blank inside a number is
written `_`: `G5LE-1_DC5`. A number of the list that the document does not know has `-` in all cells behind it, and a line in `notes.md`.

- `case`: a short name of your own for the case, `SOT-23-5`; the same name in `case.csv` and `lands.csv`. The program finds by the order
  number which case of the other reader is meant.
- `ambient`: `-40C..125C`, the range that the table of order numbers gives this number ("Op Temp"), else that of the recommended conditions.
- `packing`: `reel 3000`, `tube 50`, `tray 490`, `bag 100`, `cut 10`, `box 25`; `-` if the document does not say.
- `differs`: what one chooses with this number, where that is not the same as in the first line `number`: `item=value` with an item or a
  limit of the family (`output_voltage=1.8V`, `amps=2A`, `zener=5.1V`, `inductance=10uH`), several parted by a blank, and nothing that only
  follows from it: the version for 2 A has a lower current limit, too, but one chooses it for the 2 A. `-` for the first line and for what
  differs in nothing but case, range or packing.

## 3. `pins.csv`: which pad is what

`pad,name,kind`, or `part,pad,name,kind` if the numbers of the list do not all have the same pins at the same pads; then a full table for
each of them.

One line for each pad of the case, in the order of their numbers, also for pads without use. A pin with three pads has three lines. The
metal pad below the case is always `EP`, whatever number the document gives it, and so is the cooling tab of a power case that has no
number. If the document prints no numbers but only names, count as the case is always counted, seen **from above**: from the lead at the
mark, or the upper left one of the side with more leads, against the clock (SOT-23 with three leads: 1 and 2 on the side with two, 3 alone).
Mind drawings that show the part from below.

`name` is that of the table of pins (not of the ratings). A bar, star or slash for "active low" is written as an `n` before it (`nRESET`,
`nMR`; an `n` that is printed is not doubled), a sign as it is printed (`IN+`, `D-`, not `INN`), and a name with a stroke whole
(`EN/UVLO`); of a second name in brackets nothing is taken (`PB7 (SDA)` is `PB7`). Parts that were finished before 27 December may stay
without that `n`. `EP` is called `EP`, too; only if the table gives it in one line with another pin it has the name of that pin
(`GND`, `VIN`), and in a transistor that of its end (`D`); the program compares its kind and not its name. Pads without a connection are
`NC`. Contacts of a connector without names are `P1`, `P2`, ..; its solder tabs `TAB1`, `TAB2`, .. at pads `M1`, `M2`, ..;
the legs of a metal shell are `SHELL`, all of them, at pads `M1`, `M2`, .. too, whatever the document calls these (`S1`, `EH1`)

`kind`, the first line that fits:

| kind | is |
|---|---|
| `no-connect` | has no function or must stay open; a tab that only holds the part |
| `ground` | the pin that voltages are counted from, and all that has to be joined with it: GND, VSS, PGND, AGND, the pad below if the document ties it to ground |
| `power-in` | takes the supply, or one of several supplies; also the negative one of an amplifier |
| `power-out` | gives a supply to others: the output of a regulator, load switch, charger or reference, and the switching pin of a **step-down** converter |
| `passive` | an end of a part without supply (resistor, diode, transistor, contact, coil), the outputs to a motor or to a gate, and pins that carry their current or their floating supply: VS, VB, HS, HB, BST of a gate driver, sense resistors |
| `open-drain` | only pulls down: open drain or open collector, also where the pin listens too (SDA, LIN) |
| `bidir` | a logic pin that is input and output in turn |
| `output` | a logic output that drives high and low |
| `input` | a logic input, also the enable pin with a threshold of its own |
| `analog` | everything else: feedback, compensation, soft start, bootstrap and coil pins of converters, set resistors, thermistors, both sides of amplifiers and analog switches, bus lines A, B, CANH, CANL, RS-232 outputs and pump capacitors |

## 4. `limits.csv`: what it bears and what it is made for

`part,what,pin,low,high,page`

`part` is `all`, or a number if the limit is not the same for all of the list. Numbers carry their unit. `pin` is a name out of `pins.csv`,
several with a blank between them (`IN1 IN2`), all that begin alike with a star (`PA*`); empty for a limit of the whole part. An end that
the document does not give is `-`. The family says which words it needs; each of them has to be there, with two `-` if the document is
silent.

| what | of | which numbers |
|---|---|---|
| `absolute` | pin | absolute maximum ratings against ground, both ends, for good: what holds for some nanoseconds or milliseconds is for `notes.md`. One line for each pin but grounds and pads without connection, two `-` for a pin that the table does not name. |
| `over-supply` | pin | a limit that hangs on another pin: `VIN + 0.3 V` is `high` `0.3V`, "8 V above PH" is `8V`, "VIN" alone is `0V`; `low` is `-`. It stands beside the line `absolute`, whose `high` is then `-`, or the voltage if both are printed ("VIN + 0.3 V or 6 V, whichever is less": `6V`; an output that bears 6.5 V while it is switched off, and VCC + 0.5 V while it drives: `6.5V`). Which pin it counts from stands in `values.csv`, `counts_from`. |
| `operating` | pin | recommended operating conditions, both ends: for each `power-in`, and for each other pin that this table names. Without such a table the input or supply range of the characteristics, then that of the first page. An end that hangs on another pin ("VOUT + 0.5 V") is `-`, or the voltage if both are printed. |
| `max` | pin | `high`: the current that an `output`, `open-drain` or `bidir` may carry for good. From the recommended conditions (of IOH and IOL the smaller amount); without one there, the test current of the guaranteed low level (VOL), or the `least` of IOL if the table prints that instead; without that the maximum rating. With several supply voltages the line at 3 V or 3.3 V, else that of the highest one; of several currents there the largest. |
| `amps` | part | `high`: the current it is made for, see the family |
| `peak-amps` | part | `high`: the current for a short time, see the family |
| `volts` | part | `high`: the voltage it blocks or is made for, see the family |
| `watts` | part | `high`: dissipation at 25 °C ambient, for your case, as a number of its own; `-` for "internally limited", for pulses, and for a part whose case or leads are kept cool (TC, Tmb, TL, "infinite heatsink") |
| `theta-ja` | part | `high`: junction to ambient, for your case. Steady state before "t ≤ 10 s"; the typical value before the highest if both are printed; the JEDEC or standard board before an evaluation board; then the first printed |
| `junction` | part | the junction temperature at which it is made to work: recommended conditions or "operating junction temperature"; without one the absolute maximum rating. One printed end only: the other is `-` |
| `ambient` | part | the ambient (free-air) temperature at which it is made to work: recommended conditions, else the head of the characteristics, else the table of order numbers ("Op Temp"), also where everything else in the document speaks of the junction |
| `esd-hbm` | part | `high`: human body model, without sign. If pins differ, the lowest value |
| `esd-contact` | part | `high`: IEC 61000-4-2, contact discharge, without sign, of a protective part |
| `esd-bus` | part | `high`: IEC 61000-4-2, contact discharge, without sign, at the bus pins of a transceiver |
| `standoff` | part | `high`: reverse stand-off (working) voltage of a surge clamp |
| `gate` | part | `high`: how far the gate may stand from the source either way, without sign; of a bipolar transistor VEBO |

## 5. `values.csv`: the items of the family

`item,least,typical,most,unit,condition,page`, with a column `part` in front if an item is not the same for all numbers of the list: then
the number, or `all`.

All items of the family, in its order. Under **at** stands what `condition` has to name; `each vgs` asks for one line for each `vgs` that
the table prints, or a single line with `-` if it prints none; `curve 5%` is read off a curve, and two readings that far apart count as
equal. Mind the grid and logarithmic scales. Under **unit** stand the units that fit, or the words to choose from; `text` is a short name;
the unit of words and names is `-`.

A part with two different transistors (N and P, NPN and PNP) is read like two parts: `part` is then the number with `:n` or `:p` behind it,
in `limits.csv` and `values.csv`.

## 6. `case.csv`: the drawing of the case

`case,item,least,typical,most,unit,page`: all items for each case that a number of the list comes in. "Across" is the way from one row of
leads to the other, "along" the way along a row; of a part with two ends "across" is from end to end. If the drawing gives millimetres and
inches, take the millimetres. If the document has no drawing and names none, all are `-`.

| item | unit | which number |
|---|---|---|
| `pads` | x | how many pads there are, the one below and tabs included; as many as `pins.csv` has lines |
| `pitch` | mm | the smallest step between leads, along the row, that the drawing prints: 0.95 for every SOT-23, also the one with three leads |
| `span` | mm | across, over all: from the tip of a lead to the tip of the opposite one; without leads that stand out (QFN, chip) the case itself; leads through the board: from row to row, `-` for a single row |
| `span_along` | mm | the same the other way, only for cases with pads on four sides |
| `lead_length` | mm | the length of a lead that lies on the board (foot, terminal) |
| `lead_width` | mm | |
| `body_across` | mm | the body without leads, in the direction of `span`: from lead to lead. A diode with a lead at either end has its longer side here, and so has a chip with two pads |
| `body_along` | mm | the body the other way, the direction in which `pitch` is counted |
| `height` | mm | from the board to the top |
| `leads_down` | mm | wired parts: how far the leads reach down from the surface they stand on |
| `below_across` | mm | the metal pad below the case |
| `below_along` | mm | |
| `tab_width` | mm | the wide lead or cooling tab of a power case; not the solder tabs of a connector, which stand in `lands.csv` |
| `tab_length` | mm | what of it lies on the board |
| `land_pitch` | mm | from here on the pads on the board that the maker recommends ("land pattern", "recommended footprint"): the copper, not the openings in the mask or for the paste. All `-` if the case has a `lands.csv` |
| `land_centres` | mm | across, between the middles of opposite pads |
| `land_outer` | mm | across, over all |
| `land_inner` | mm | across, the gap between opposite pads |
| `land_length` | mm | of one pad, across |
| `land_width` | mm | of one pad, along |
| `land_below_across` | mm | the pad below the case |
| `land_below_along` | mm | |
| `land_tab_width` | mm | the pad for the tab |
| `land_tab_length` | mm | |

Only what is printed: if the drawing has the outer and the inner distance and not the length of a pad, the length is `-`. Dimensions without
a tolerance ("BSC", "basic", "REF", in a frame or in brackets) are `typical`. One with its tolerance behind it is reckoned: `1.68 ± 0.07` is
`least` 1.61, `typical` 1.68 and `most` 1.75.

## 7. `lands.csv`: pads that do not stand in equal rows

`case,pad,x,y,width,height,drill,page`: needed for connectors, switches and relays, and for any other case whose pads are not all alike in
rows. Millimetres without a unit. One line for each pad and hole. `x` runs to the right and `y` up, **seen from the side of the part**; if
the drawing shows the solder side, mirror it. Where the zero lies is up to you: the program moves both drawings together. Here you may add
up the dimensions that are printed. `width` is along `x`, `height` along `y`; both are `-` if the drawing shows only the hole. `drill` is a
diameter without its tolerance, `0.6x1.7` for a slot, `-` for a pad on the surface. A hole without copper has the pad `hole`. A family that
needs this file and a document without a recommended pattern: no `lands.csv`, and a line in `notes.md` that says so and names the file.

## 8. `notes.md`

At most ten lines, in your own words: what surprised you; where the document contradicts itself; which conditions a designer overlooks;
where you were unsure which line this page means.

## 9. Blocks: items that many families share

A family names behind its colon the blocks that it takes in; their items follow after its own.

### chip

| limit | which number |
|---|---|
| absolute | each pin |
| operating | each `power-in` |
| max | each `output`, `open-drain` and `bidir` |
| watts | |
| theta-ja | |
| junction | |
| ambient | |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| theta_jb | C/W | | junction to board, RθJB; not the characterization parameter ψJB |
| theta_jc_bottom | C/W | | junction to case at the bottom, RθJC(bot); one RθJC without a side counts here only if the case has a metal pad below |
| junction_most | C | | highest junction temperature of the absolute maximum ratings |
| shutdown_temperature | C | | junction temperature at which the part switches itself off |
| shutdown_release | C | | temperature at which it comes back, if printed as such |
| shutdown_hysteresis | C | | by how much it has to cool down, if printed as such |
| counts_from | text | each pin | for each line `over-supply` of `limits.csv` the pin that it counts from, of several pins with the same supply (AVIN and PVIN) the first in `pins.csv`; `pin=-` and `-` if there is none |

### enable

The pin that switches the part on: EN, ON, SHDN, CE. Voltages against ground. All are `-` if there is no such pin. Tables speak of it in one
of two ways, and their numbers tell which, not the names.

- **Input levels**, `enable_high` and `enable_low`: "high" (rising, on) has its number under MIN, and "low" (falling, off) under MAX. What
  stands at the other end only says how far one may go, and is left out: 0 under MIN of "low", and the supply (`VIN`) or the highest voltage
  of the pin under MAX of "high". Typical values that lie beyond (MIN 0.9 V and TYP 0.65 V for "high") are left out as well.
- **Thresholds**, `enable_rise` and `enable_fall`: everything else, with typical values between the ends, or with "high" under MAX.

Fill that pair; the other one is `-`.

| item | unit | at | which number |
|---|---|---|---|
| enable_high | V, xVCC | | input level that surely switches on, VIH: `least` |
| enable_low | V, xVCC | | input level that surely switches off, VIL: `most` |
| enable_rise | V | | threshold while the voltage rises |
| enable_fall | V | | threshold while the voltage falls |
| enable_active | word: high low | | the level that switches the part on |
| enable_open | word: on off | | what the part does while the pin is open, if the document says it |
| enable_ohms | ohm | | resistor inside the part at this pin |
| enable_current | A | | current at this pin while the part is on |

### lockout

Undervoltage lockout: the supply (of a converter its input, of a driver the main or motor supply) at which the part starts and stops by
itself. Of several supplies it is the one that the current of the load comes from, and not the one of the logic: IN beside VDD, VM beside VCC,
VCC2 beside VCC1 of an isolated driver.

| item | unit | at | which number |
|---|---|---|---|
| lockout_rise | V | | supply above which it starts ("rising", "start", "turn-on", "needed to start up") |
| lockout_fall | V | | supply below which it stops |
| lockout_hysteresis | V | | the difference, if it is printed as such |

### inputs

Each logic input, also the enable input of a logic or interface chip; levels and thresholds are told apart as under `enable`. Pins with one
line in the table share one: `pin=IN1/IN2`. `vcc` is the range of supply that the line holds for, `vcc=-` if the table names none or has one
line for the whole range.

| item | unit | at | which number |
|---|---|---|---|
| input_high | V, xVCC | each pin vcc | input level that is surely read as high, VIH: `least` |
| input_low | V, xVCC | each pin vcc | input level that is surely read as low, VIL: `most` |
| input_rise | V, xVCC | each pin vcc | threshold with rising voltage, of Schmitt inputs and where the table gives thresholds |
| input_fall | V, xVCC | each pin vcc | threshold with falling voltage |
| input_ohms | ohm | each pin | resistor inside the part at this pin |
| input_pull | word: up down | each pin | where that resistor, or a current source inside, pulls the open pin |
| input_current | A | each pin | input current (leakage), the highest that the table prints for this pin, under `most`; the other columns are `-` if there is a MAX. The leak of an `open-drain` pin that is off counts, too |

## 10. Families

### linear-regulator: enable, lockout, chip

Pins: input `power-in`, output `power-out`, enable `input`, adjust, sense, bypass and noise pins `analog`, power good `open-drain`; a tab
that is the output is `power-out`.

| limit | which number |
|---|---|
| amps | output current for which it is made: recommended conditions, else "output current" or "maximum output current" of the characteristics, in whichever column, else the first page. Not the current limit, not the absolute maximum |

| item | unit | at | which number |
|---|---|---|---|
| output_voltage | V | | `typical`: the nominal voltage of this number, also if only the number tells it. `least` and `most` if they are printed in volts |
| output_tolerance | % | | the same if printed in percent; the line that covers the widest range of load and temperature |
| reference_voltage | V | | adjustable ones: what it keeps at its ADJ or FB pin, or between output and ADJ |
| adjust_current | A | | adjustable ones: current of that pin |
| adjust_range | V | | adjustable ones: `least` and `most` output that can be set |
| dropout | V | each iout | input minus output where it stops regulating, for each load that is printed for your output voltage and case |
| current_limit | A | | current limit of the output, by whatever name; if a single one is printed, it is this one, even if it is called short-circuit current |
| short_current | A | | a second, lower number for a shorted output (foldback) |
| quiescent_current | A | iout | own current while it regulates ("quiescent"; without such a line "ground" or "supply current"), at the smallest load printed |
| loaded_current | A | iout | the same line of the table at the largest load printed; `-` if there is only one load |
| shutdown_current | A | | own current while it is switched off |
| line_regulation | V, %/V, V/V, % | vin | as printed; `vin` is the range |
| load_regulation | V, %/A, V/A, % | iout | as printed; `iout` is the range |
| startup_time | s | | from switching on to the regulated output: turn-on, start-up or soft-start time |
| input_capacitor | F | | `least`: the smallest that the document demands; `typical`: the one that it recommends |
| output_capacitor | F | | the same at the output; `most`: the largest that is allowed |
| output_esr | ohm | | series resistance that the output capacitor may have |
| discharge_ohms | ohm | | resistance that empties the output while it is off |
| reverse | word: diode blocked | | with the output above the input: `diode` if the document says that current then flows back to the input, also if it only warns of it and names no diode; `blocked` if it says that the part stops it |

### step-down: enable, lockout, chip

Pins: input `power-in`, switching pin `power-out`, enable `input`, power good `open-drain`; bootstrap, feedback, compensation, soft start,
frequency `analog`; an internal supply `power-out`.

| limit | which number |
|---|---|
| amps | continuous output current for which it is made: recommended conditions, else the first page. Not a limit of the switch |

| item | unit | at | which number |
|---|---|---|---|
| output_voltage | V | | versions with a fixed output: as printed; `-` for adjustable ones |
| feedback_voltage | V | | what it keeps at its feedback pin; `-` for fixed ones |
| feedback_current | A | | current of that pin |
| output_range | V | | `least` and `most` output that can be set, as printed (not reckoned from a duty cycle) |
| frequency | Hz | rt | switching frequency; if a resistor sets it, the line with its pin open, `rt=open`, else the first line with the resistor `rt`; `rt=-` if it is fixed |
| frequency_range | Hz | | `least` and `most` that can be set by a resistor or a clock |
| high_ohms | ohm | | on-resistance of the switch to the input, at the highest supply printed |
| low_ohms | ohm | | on-resistance of the switch to ground, same line; `-` if a diode does its work |
| rectifier | word: inside diode | | the lower switch is in the part, or it needs a diode outside |
| high_limit | A | | current limit of the switch to the input (peak) |
| low_limit | A | | current limit of the switch to ground (valley, sourcing) |
| on_time_least | s | | shortest time that the switch is on |
| off_time_least | s | | shortest time that it is off |
| duty_most | % | | largest duty cycle |
| softstart_time | s | | soft start that is built in |
| softstart_current | A | | current out of the soft-start pin |
| quiescent_current | A | | own current while enabled and not switching, without load |
| shutdown_current | A | | own current while disabled |
| light_load | word: skip fixed pin | | with little load it leaves pulses out, keeps its frequency, or a pin decides |
| control | word: peak-current valley-current on-time voltage | | the kind of control that the document names |
| compensation | word: inside outside | | a network at a COMP pin is needed (`outside`) or not |
| amplifier_gm | A/V | | outside compensation: transconductance of the error amplifier |
| power_gm | A/V | | outside compensation: from the COMP voltage to the current of the switch |
| overload | word: limit hiccup latch foldback | | what it does when the output is shorted for long |
| hiccup_wait | s | | time that it stays off before it tries again |
| good_rise | % | | power good: share of the output above which it lets go, output rising from below (a window above the nominal voltage is not asked) |
| good_fall | % | | power good: share of the output below which it pulls down |
| inductor | H | vout | table of recommended parts: the line for 3.3 V, else the first; without a table the first circuit that has values. `vout` is the output voltage of that line or circuit as it stands there (`1.8V..` for "1.8 V ≤ VOUT") |
| input_capacitor | F | | `typical`: the same place; `least`: what the text demands ("or higher", "over", "at least"). Both if both are printed; a `typical` below the `least` is left out |
| output_capacitor | F | vout | same line as the inductor, with its `vout`; several side by side are added up: 2 x 22 µF is 44 µF |
| boot_capacitor | F | | between bootstrap and switching pin |
| discharge_ohms | ohm | | resistance that empties the output while it is off |

### step-up: enable, lockout, chip

Pins: input `power-in`, output `power-out` (`analog` if the pin only measures), switching pin, feedback and compensation `analog`.

| limit | which number |
|---|---|
| amps | output current, only if one is promised in the recommended conditions; the limit of the switch is not one |

| item | unit | at | which number |
|---|---|---|---|
| output_voltage | V | | versions with a fixed output |
| feedback_voltage | V | | what it keeps at its feedback pin |
| feedback_current | A | | current of that pin |
| output_range | V | | `least` and `most` output that can be set |
| start_voltage | V | | `most`: input with which it surely starts, if printed besides the operating range |
| frequency | Hz | rt | switching frequency, as for step-down; if a level at a pin chooses, the line with the pin low |
| low_ohms | ohm | | on-resistance of the main switch, from the switching pin to ground, at the highest voltage printed |
| rectifier | word: inside diode | | the way to the output is a switch in the part, or a diode outside |
| high_ohms | ohm | | on-resistance of that switch |
| switch_limit | A | rset | current limit of the main switch; `rset` the resistor that sets it in this line, `rset=-` if it is fixed |
| limit_kind | word: peak valley | | what the limit is said to act on |
| limit_by_resistor | word: yes no | | a resistor at a pin sets the limit |
| on_time_least | s | | shortest time that the main switch is on |
| off_time_least | s | | shortest time that it is off |
| duty_most | % | | largest duty cycle |
| softstart_time | s | | soft start that is built in |
| softstart_current | A | | current out of the soft-start pin |
| overvoltage_rise | V | | output at which it stops switching |
| overvoltage_hysteresis | V | | by how much it has to fall again |
| quiescent_current | A | | own current taken from the input, enabled, not switching |
| output_current_own | A | | own current taken from the output, enabled, not switching |
| shutdown_current | A | | own current while disabled |
| disconnects | word: yes no | | while disabled nothing flows from input to output |
| light_load | word: skip fixed pin | | as for step-down |
| compensation | word: inside outside | | a network at a COMP pin is needed or not |
| amplifier_gm | A/V | | outside compensation: transconductance of the error amplifier |
| power_gm | A/V | | outside compensation: from the COMP voltage to the current of the switch |
| inductor | H | | recommended value, typical application |
| input_capacitor | F | | recommended value |
| output_capacitor | F | | recommended value |

### buck-boost: enable, lockout, chip

Pins: input `power-in`, output `power-out`, both coil pins `analog`, mode pin `input`, power good `open-drain`.

| limit | which number |
|---|---|
| amps | output current of the recommended conditions, else the first page: the larger one if it names two, for step-down operation |

| item | unit | at | which number |
|---|---|---|---|
| output_voltage | V | | versions with a fixed output |
| feedback_voltage | V | | what it keeps at its feedback pin |
| output_range | V | | `least` and `most` output that can be set |
| frequency | Hz | rt | switching frequency, as for step-down |
| in_high_ohms | ohm | | on-resistance between input and the first coil pin |
| in_low_ohms | ohm | | between the first coil pin and ground |
| out_low_ohms | ohm | | between the second coil pin and ground |
| out_high_ohms | ohm | | between the second coil pin and output |
| switch_limit | A | vin | current limit of the switches; `vin` as printed |
| boost_current | A | vin | output current while stepping up, as printed on the first page |
| softstart_time | s | | soft start that is built in |
| quiescent_current | A | | own current from the input, power save, no load |
| output_current_own | A | | own current from the output, same line |
| shutdown_current | A | | own current while disabled |
| disconnects | word: yes no | | while disabled nothing flows from input to output |
| light_load | word: skip fixed pin | | as for step-down |
| inductor | H | | recommended value |
| input_capacitor | F | | recommended value |
| output_capacitor | F | | recommended value |

### load-switch: enable, lockout, chip

Also ideal diodes and selectors of two supplies that have their switch inside. Pins: input `power-in`, output `power-out`, status
`open-drain`, set and slope pins `analog`.

| limit | which number |
|---|---|
| amps | continuous current: recommended conditions, else absolute maximum ratings |
| peak-amps | pulsed current of the same tables |

| item | unit | at | which number |
|---|---|---|---|
| switches | x | | how many switches there are |
| on_ohms | ohm | each vin | on-resistance, 25 °C for `typical`, whole range for `most` |
| quiescent_current | A | vin | own current while on, without load, at the highest `vin` printed |
| shutdown_current | A | vin | own current while off, output open, at the highest `vin` printed |
| leakage | A | vin | current from input to output while off, at the highest `vin` printed |
| limit_current | A | | current limit that is built in |
| limit_constant | V | | limit set by a resistor R: K of I = K / R, amperes times ohms, only if the formula has this form |
| limit_set | A | each rset | limit for each resistor that the table prints |
| short_current | A | | current into a shorted output |
| limit_delay | s | | time until the limit acts after a short |
| on_delay | s | vin | turn-on delay, at the highest `vin` printed |
| rise_time | s | vin ct | rise time of the output, same line; `ct` is the capacitor at the slope pin, `ct=0F` for none |
| off_delay | s | vin | turn-off delay, same line |
| slope_formula | word: yes no | | the document has a formula for the slope over the capacitor |
| discharge_ohms | ohm | | resistance that empties the output while it is off |
| reverse | word: diode blocked | | with the output above the input while it is **off** |
| reverse_threshold | V | | output above input at which it blocks |
| status_low | V | isink | low level of the status pin |
| status_delay | s | | time from the fault to the status pin |
| input_capacitor | F | | recommended value |

### efuse: enable, lockout, chip

Switches that watch current and voltage and open by themselves. Pins: input `power-in`, output `power-out`, fault and power good
`open-drain`, all that a resistor or capacitor sets `analog`, thresholds with a divider `input`.

| limit | which number |
|---|---|
| amps | highest continuous current: recommended conditions, else the first page |

| item | unit | at | which number |
|---|---|---|---|
| on_ohms | ohm | | on-resistance; 25 °C for `typical`, whole range for `most` |
| quiescent_current | A | | own current while on, into the pin where the current of the load comes in; that of a second supply goes into `notes.md` |
| shutdown_current | A | | the same while off |
| limit_constant | V | | K of I = K / R, amperes times ohms, only if the formula has this form |
| limit_set | A | each rset | limit for each resistor that the table prints |
| limit_open | A | | limit with the set pin open; `-` if not printed |
| fast_trip | A, x, % | | current that opens it at once: as printed, in amperes or as a multiple of the limit |
| fast_delay | s | | how long that takes |
| overload | word: limit breaker | | an overload is held at the limit, or it opens after a time |
| after_fault | word: retry latch pin | | tries again by itself, stays off, or a pin or version decides |
| retry_time | s | | time until it tries again |
| overvoltage_rise | V | | input or OVP pin at which it opens |
| overvoltage_fall | V | | and at which it comes back |
| clamp_voltage | V | | output that it holds while the input is too high |
| slope_current | A | | current out of the pin that sets the slope |
| slope_gain | x | | slope of the output over the slope at that pin |
| slope_open | s, V/s | | rise time or slope of the output with that pin open |
| monitor_gain | A/A | | current out of the monitor pin for each ampere |
| reverse | word: diode blocked | | with the output above the input |
| reverse_threshold | V | | output above input at which it blocks |
| fault_ohms | ohm | | resistance of the fault pin while low |
| fault_low | V | isink | or its low level, if that is printed |

### mosfet

Pins: all `passive`, named `G`, `D`, `S`; several transistors `G1 D1 S1 G2 D2 S2`, in a part with N and P channel the N channel is 1 unless
the document numbers them; two drains or sources joined inside `D1/D2`. The pad below is that of the drain: name `D`. In `limits.csv` and
`values.csv` a part with an N and a P channel has `:n` and `:p`.

| limit | which number |
|---|---|
| volts | drain to source, VDS of the maximum ratings |
| amps | continuous drain current at 25 °C **ambient** (TA). Steady state before "t ≤ 10 s" and "t = 5 s"; the highest gate voltage. `-` if the table knows only 25 °C of the case (TC, Tmb) |
| peak-amps | pulsed drain current, IDM |
| gate | VGS of the maximum ratings, for good; if both ends differ, the smaller amount |
| watts | dissipation at 25 °C ambient, same choice as `amps` |
| theta-ja | same choice; several areas of copper: the largest |
| junction | junction (and storage) temperature |

| item | unit | at | which number |
|---|---|---|---|
| channel | word: n p | | |
| transistors | x | | how many of this kind are in the case |
| gate_threshold | V | id | VGS(th), 25 °C |
| on_ohms | ohm | each vgs; id | RDS(on) at 25 °C, for each gate voltage of the table |
| on_ohms_hot | ohm | vgs tj | the first line of the table that is warmer than 100 °C |
| transconductance | S | vds id | gfs |
| input_capacitance | F | vds | Ciss |
| output_capacitance | F | vds | Coss, same line |
| reverse_capacitance | F | vds | Crss, same line |
| gate_ohms | ohm | | gate resistance inside |
| gate_charge | nC | each vgs; vds id | total gate charge Qg |
| gate_source_charge | nC | vds id | Qgs |
| gate_drain_charge | nC | vds id | Qgd |
| plateau | V | | gate plateau voltage, if printed in a table |
| diode_voltage | V | is | forward voltage of the body diode, 25 °C |
| diode_current | A | | continuous current of the body diode |
| case_amps | A | | continuous drain current at 25 °C of the case, what the silicon bears |
| case_amps_package | A | | the same, what the package bears, if both are printed |
| theta_jc | C/W | | junction to case or mounting base at the bottom |
| theta_jl | C/W | | junction to lead or foot, if that is printed instead |
| gate_diode | word: yes no | | the document shows or names a protection diode at the gate |

### bipolar

Pins: `B`, `E`, `C`, all `passive`; with two transistors `B1 E1 C1 B2 E2 C2`. The hFE rank is that of the order number.

| limit | which number |
|---|---|
| volts | collector to emitter, VCEO |
| amps | continuous collector current |
| peak-amps | peak collector current |
| gate | emitter to base, VEBO |
| watts | dissipation at 25 °C ambient, on the smallest board that is printed |
| theta-ja | same board |
| junction | |

| item | unit | at | which number |
|---|---|---|---|
| polarity | word: npn pnp | | |
| transistors | x | | how many of this kind are in the case |
| darlington | word: yes no | | |
| base_ohms | ohm | | resistor in front of the base (R1); `-` without one |
| shunt_ohms | ohm | | resistor between base and emitter (R2); `-` without one |
| collector_base | V | | VCBO |
| gain | x | each ic; vce | hFE, for each collector current of the table, for your rank |
| saturation | V | each ic ib | VCE(sat) |
| base_saturation | V | each ic ib | VBE(sat) |
| base_voltage | V | ic vce | VBE(on), first line |
| transition | Hz | ic | fT |
| output_capacitance | F | vcb | Cob, collector to base |
| input_capacitance | F | veb | Cib, base to emitter |
| theta_jc | C/W | | junction to case, collector or mounting base at the bottom |
| theta_jl | C/W | | junction to lead, solder point or foot, if that is printed instead |

### diode

Rectifiers, Schottky and switching diodes, one or two in a case. Pins, all `passive`: one diode `K` and `A`, the end with the band is pad 1
unless the document numbers the pads; two diodes `K1 A1 K2 A2`, and a pad that both share `K`, `A`, or `K1A2` in a series pair.

| limit | which number |
|---|---|
| volts | repetitive peak reverse voltage, VRRM (else VR, VRWM) |
| amps | average forward current, IF(AV) (else IF) |
| peak-amps | surge current IFSM, one half of a sine wave of 8.3 ms or 10 ms; if only other pulses are printed the one nearest to 10 ms |
| watts | dissipation at 25 °C ambient |
| theta-ja | |
| junction | |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| diodes | x | | how many there are |
| arrangement | word: single series common-cathode common-anode separate | | |
| amps_temperature | C | where | temperature up to which `amps` holds; `where` is `lead`, `case` or `ambient` |
| surge_time | s | | length of the pulse of `peak-amps` |
| forward | V | each if | forward voltage of the table at 25 °C, for each current; `least` and `most` at 25 °C, too |
| forward_curve | V | each if; curve 5% | typical curve at 25 °C, at one hundredth, one tenth and all of `amps` |
| reverse | A | each vr tj | reverse current of the table, for each line; `tj` is the temperature, whichever it is |
| reverse_curve | A | each tj; vr curve 30% | Schottky diodes only: typical curve at a fifth of `volts`, at 25 °C and at 100 °C (else the curve next to it) |
| capacitance | F | vr | junction capacitance |
| recovery | s | | reverse recovery time |
| theta_jl | C/W | | junction to lead; junction to case if that is printed instead |

### zener

Pins: `K` (band, pad 1) and `A`, `passive`. Limits and items are those of each number of the list; the lines that hold for the series have
`all`.

| limit | which number |
|---|---|
| watts | dissipation at 25 °C ambient, on the smallest board that is printed |
| amps | largest continuous Zener current, IZM, if printed |
| theta-ja | same board |
| junction | |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| zener | V | iz | Zener voltage: `least`, nominal, `most` at the test current |
| slope | ohm | iz | dynamic resistance at the test current, ZZT |
| knee | ohm | iz | dynamic resistance at the small current, ZZK |
| reverse | A | vr | leakage at the voltage of the table |
| forward | V | if | forward voltage, first line |
| drift | V/C, %/C | | temperature coefficient, both ends |
| capacitance | F | | as printed in a table |

### tvs

Surge clamps and ESD protection, also arrays. Pins `passive`: one line `K` (band, pad 1) and `A`, both ways `P` and `N`; arrays with the
names of the document, its ground `GND` is `ground`.

A series has a line of voltages for each number. Here `differs` names all four that a design needs, for every number but the first:
`standoff=24V breakdown=26.7V..29.5V clamp=38.9V peak-amps=10.3A`, and `direction=both` before them where the number clamps both ways.

| limit | which number |
|---|---|
| standoff | reverse stand-off or working voltage, VRWM |
| peak-amps | IPP of the table, for the longest pulse that is printed (10/1000 µs before 8/20 µs) |
| watts | steady dissipation, not that of a pulse |
| theta-ja | |
| junction | |
| esd-contact | IEC 61000-4-2, contact |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| direction | word: one both | | clamps one way or both |
| lines | x | | lines that are protected |
| breakdown | V | it | breakdown voltage VBR at the test current |
| clamp | V | each ipp pulse | clamping voltage, for each line of the table; `pulse=10/1000us`, `pulse=8/20us`, `pulse=tlp` |
| pulse_power | W | pulse | peak pulse power for the pulse of `peak-amps` |
| reverse | A | vr | leakage at the stand-off voltage |
| capacitance | F | vr | line to ground at the lowest voltage printed |
| capacitance_curve | F | vr curve 10% | clamps without that line: typical curve at the stand-off voltage |
| forward | V | if | forward voltage of a clamp for one direction |
| dynamic_ohms | ohm | | dynamic resistance, if printed |

### bridge

Four rectifiers. Pins `PLUS`, `MINUS`, `AC1`, `AC2`, `passive`; AC1 is the AC pad with the lower number.

| limit | which number |
|---|---|
| volts | VRRM |
| amps | average output current, on a board, without a heatsink; the first line if there are two boards |
| peak-amps | IFSM, one half of a sine wave |
| watts | dissipation at 25 °C ambient |
| theta-ja | |
| junction | |

| item | unit | at | which number |
|---|---|---|---|
| amps_temperature | C | where | temperature up to which `amps` holds; `lead`, `case` or `ambient` |
| surge_time | s | | length of the pulse of `peak-amps` |
| forward | V | each if | of one diode, 25 °C |
| reverse | A | each vr tj | of one diode |
| capacitance | F | vr | of one diode |
| recovery | s | | reverse recovery time |

### led

Pins `K` and `A`, `passive`; several colours `K`, `R`, `G`, `B` or as the document names them. Each colour of a lamp with several is read
like a part: `part` is the number with `:red`, `:green`, `:blue`.

| limit | which number |
|---|---|
| amps | continuous forward current |
| peak-amps | pulsed forward current |
| volts | reverse voltage of the maximum ratings; not the voltage at which leakage is measured |
| watts | dissipation |
| ambient | operating temperature |
| junction | |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| colour | word: infrared red orange yellow green blue white ultraviolet | | |
| wavelength | m | if | dominant wavelength, infrared: peak; `-` for white |
| forward | V | if | forward voltage of the table |
| forward_curve | V | each if; curve 5% | typical curve at 1 mA, at 5 mA and at the current of the table |
| intensity | cd, lm, W/sr, W | if | luminous intensity (flux, radiant intensity) of the table, for the whole range of bins |
| angle | deg | | viewing angle between the points of half intensity (2θ½) |
| pulse_duty | % | | duty cycle for which `peak-amps` holds |

### op-amp: chip

Pins: inputs, outputs, offset and reference pins `analog`; the positive supply `power-in`; the negative one `ground` if the document calls
it GND or VSS, `power-in` if it is V- or VEE. Several amplifiers keep the names of the document (`OUT A`, `IN- A`). Voltages of "V+ minus
V-" are written at the positive supply. `max` is needed only where a recommended output current is printed.

| limit | which number |
|---|---|
| amps | output current of the maximum ratings, for good |

| item | unit | at | which number |
|---|---|---|---|
| amplifiers | x | | how many are in the case |
| offset | V | | input offset voltage at 25 °C |
| offset_hot | V | | the same over the range of temperature |
| offset_drift | V/C | | |
| bias_current | A | | input bias current at 25 °C |
| common_low | V | | lowest input voltage at which it works, counted from the negative supply: `V- - 0.1 V` is `-0.1`. If the table prints volts at a given supply, subtract |
| common_high | V | | highest input voltage, counted from the positive supply: `V+ - 2 V` is `-2` |
| gain | dB, V/V | rl | open-loop gain, first line; `V/mV` is written `V/V` with three zeros more |
| bandwidth | Hz | | gain-bandwidth product, else unity-gain bandwidth |
| slew | V/s | | slew rate, `V/us` |
| swing_low | V | each rl | output above the negative supply. If the table prints the output voltage at a given supply, subtract |
| swing_high | V | each rl | output below the positive supply, without sign |
| short_source | A | | short-circuit current out of the output |
| short_sink | A | | into the output; the same as above if one number is printed for both |
| output_ohms | ohm | | open-loop output resistance |
| load_capacitance | F | | the largest capacitor that the document allows straight at the output at gain 1, without a resistor in between, as a number in a table or a sentence; `-` if there is only a curve, or if it is allowed only with more gain or a resistor |
| supply_current | A | | without load, as printed |
| supply_current_of | word: one all | | the line above is for one amplifier or for all in the case |

### comparator: chip

Pins as for op-amp; an output with open collector or drain is `open-drain`.

| limit | which number |
|---|---|
| amps | output current of the maximum ratings, for good |

| item | unit | at | which number |
|---|---|---|---|
| comparators | x | | how many are in the case |
| output | word: open-drain push-pull | | |
| offset | V | | input offset voltage at 25 °C |
| offset_hot | V | | the same over the range of temperature |
| hysteresis | V | | hysteresis inside |
| bias_current | A | | input bias current at 25 °C |
| common_low | V | | as for op-amp |
| common_high | V | | as for op-amp |
| delay_falling | s | each overdrive | propagation delay, output going low; `overdrive=100mV`, or `overdrive=ttl` for a step of logic levels |
| delay_rising | s | each overdrive | output going high; the same number if the table prints only one |
| output_low | V | isink | low level of the output, first line |
| output_high | V | isource | push-pull: how far the high level lies below the supply |
| supply_current | A | | without load, as printed |
| supply_current_of | word: one all | | for one comparator or for all in the case |
| reference | V | | reference voltage inside, if it has one |

### reference: enable, chip

Voltage references, in series and in parallel (shunt). Pins of a series reference as for linear-regulator; a shunt reference has only
`analog` pins.

| limit | which number |
|---|---|
| amps | series: output current of the recommended conditions, else of the maximum ratings. Shunt: cathode current of the maximum ratings |

| item | unit | at | which number |
|---|---|---|---|
| kind | word: series shunt | | |
| output_voltage | V | | nominal voltage; the ends if printed in volts, for your grade, 25 °C |
| accuracy | % | | the ends if printed in percent, for your grade, 25 °C |
| drift | ppm/C | | temperature coefficient, for your grade |
| adjust_range | V | | adjustable ones: `least` and `most` voltage |
| reference_current | A | | adjustable ones: current of the reference pin |
| sink_current | A | | series: current that it can take in |
| load_regulation | ppm/A, V/A, %/A, V | iout | sourcing, as printed |
| line_regulation | ppm/V, V/V, %/V, V | vin | as printed |
| dropout | V | each iout | series |
| short_current | A | | series |
| quiescent_current | A | | series: own current, 25 °C for `typical` |
| shutdown_current | A | | series, with an enable pin |
| cathode_least | A | | shunt: smallest cathode current for which it regulates |
| dynamic_ohms | ohm | | shunt: dynamic impedance |
| output_capacitor | F | | capacitance that it allows or demands at the output |
| startup_time | s | | turn-on settling time |

### supervisor: inputs, chip

Pins: supply `power-in`, reset output `output` or `open-drain`, manual reset, watchdog and what sets it `input`, sense and delay pins `analog`.
Under `inputs` each of those inputs has its levels (`VMR_L` is `input_low`); the comparator at a sense pin is no input.

| item | unit | at | which number |
|---|---|---|---|
| threshold | V | | voltage below which it resets, supply falling: whole range of temperature for the ends |
| threshold_rise | V | | voltage above which it lets go, if printed as such |
| hysteresis | V, % | | the difference, if printed as such |
| senses | word: supply pin | | it watches its own supply, or a pin for a divider |
| output | word: open-drain push-pull | | |
| active | word: low high | | level of the output during a reset |
| delay | s | ct | time that the reset lasts after the voltage is back; `ct` is the capacitor at the delay pin, `ct=open`, `ct=-` if there is none |
| glitch | s | | shortest dip that it notices, or the delay from the dip to the reset |
| output_low | V | isink vcc | low level of the output, first line |
| output_high | V, xVCC | isource vcc | push-pull: high level of the output, first line |
| valid_from | V | | lowest supply at which the output is right |
| manual_reset | word: yes no | | it has an input for a button |
| manual_ohms | ohm | | resistor inside at that input |
| watchdog_time | s | | time after which the watchdog bites; `-` without one |
| watchdog_pulse | s | | shortest pulse at the watchdog input |
| supply_current | A | vcc | outputs open, at the highest `vcc` printed |

### logic: inputs, chip

Gates, inverters, buffers, also with open drain or with an enable input. Pins with the names of the document; a three-state output is
`output`.

| item | unit | at | which number |
|---|---|---|---|
| function | word: buffer inverter and nand or nor xor xnor and-or multiplexer | | |
| gates | x | | how many are in the case |
| gate_inputs | x | | inputs of one gate, without the enable |
| output | word: push-pull open-drain three-state | | |
| enable_level | word: high low none | | the level of the enable input that switches the outputs on |
| output_low | V | each vcc isink | VOL, `most`, over the range of temperature |
| output_high | V, xVCC | each vcc isource | VOH, `least`, over the range of temperature; `VCC - 0.1 V` is written `-0.1` with the note `;below vcc` |
| delay | s | each vcc | propagation delay from input to output, the load of the first table |
| supply_current | A | vcc | quiescent, no load, highest supply |
| supply_current_step | A | vcc | additional current with one input at a middle level (ΔICC) |
| input_capacitance | F | | |
| off_current | A | | current into the pins of a part without supply (Ioff); `-` if the document does not promise one |
| above_supply | word: yes no | | the inputs may stand higher than the supply |

### level-shifter: inputs, chip

Pins: both supplies `power-in`, lines that go both ways `bidir`, direction and enable `input`. `vcc` in the block `inputs` is the supply of
that side.

| item | unit | at | which number |
|---|---|---|---|
| lines | x | | |
| direction | word: pin auto fixed | | a pin chooses, it finds out by itself, or each line goes one way |
| direction_high | word: a-to-b b-to-a | | with such a pin: where the lines go while it is high, from the table of functions |
| enable_active | word: high low | | level of the enable at which it works; `-` without one |
| drives | word: strong weak pass | | its outputs drive, hold weakly (some kΩ), or it only joins the two sides through a transistor with pull-ups |
| pull_ohms | ohm | | pull-up resistors inside |
| hold_ohms | ohm | | resistance behind a weak output |
| pass_ohms | ohm | | on-resistance of the transistor between the sides |
| output_low | V | each pin vcc isink | VOL, `most` |
| output_high | V, xVCC | each pin vcc isource | VOH, `least` |
| supply_order | word: a-below-b any | | VCCA may not be above VCCB, or the document says that every order is allowed |
| data_rate | bit/s | drive | highest rate at the highest supplies; `drive=push-pull`, else `drive=open-drain` |
| delay | s | | A to B at the highest supplies |
| supply_current_a | A | | quiescent, no load |
| supply_current_b | A | | quiescent, no load |
| input_capacitance | F | | of a line |

### analog-switch: inputs, chip

Pins: channels and common `analog`, addresses and enable `input`, a negative supply `power-in`.

| limit | which number |
|---|---|
| amps | continuous current through one switch, of the maximum ratings |

| item | unit | at | which number |
|---|---|---|---|
| switches | x | | switches in the case that work side by side |
| ways | x | | positions that each has to choose from |
| common | text | | the common pin of each switch, by the names of `pins.csv`: `D`, `COM1/COM2`, `D+/D-` |
| chooses | text | | from the truth table, which pin the common is joined to at address 0, 1, 2 ..: `S1/S2/S3/S4`, `NC/NO`; `-` where it is joined to none: `-/A` for a switch that closes while its input is high. Several switches with one address have a blank between them: `HSD1+ HSD1-/HSD2+ HSD2-` |
| enable_active | word: high low | | level of the enable at which the switches work; `-` without one |
| on_ohms | ohm | each vcc | on-resistance, the line for the widest range of signal |
| on_ohms_flat | ohm | vcc | flatness over the signal, highest supply |
| off_leakage | A | | with the switch open, whole range of temperature for `most` |
| off_capacitance | F | | of a channel, switch open |
| on_capacitance | F | | switch closed; of the common if there is a line for it |
| on_time | s | vcc | highest supply |
| off_time | s | vcc | highest supply |
| break_time | s | | gap before the next switch closes |
| charge | nC | | charge injection |
| bandwidth | Hz | | -3 dB |
| signal_low | V | | lowest signal, counted from ground, or from the negative supply if it has one |
| signal_high | V | | highest signal, counted from the positive supply |
| supply_current | A | | quiescent, highest supply |

### crystal

Crystals and ceramic resonators. Pins `X1`, `X2`, `passive`; pads of the case `GND`, `ground`, if the document ties them to ground, else
`NC`.

| limit | which number |
|---|---|
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| frequency | Hz | | of this number |
| load | F | | load capacitance of this number, only if the document or the number itself (by its key) says it |
| tolerance | ppm | | at 25 °C |
| stability | ppm | | over the range of temperature |
| aging | ppm | | in the first year |
| esr | ohm | | equivalent series resistance (motional resistance) of this frequency |
| shunt | F | | shunt capacitance C0 |
| drive | W | | drive level: `typical` and `most` as printed |
| turnover | C | | 32 kHz: temperature of the highest frequency |
| parabola | ppm | | 32 kHz: by how much it falls for each degree squared |
| capacitors | F | | resonators: capacitors inside |

### oscillator: enable, chip

Pins: supply `power-in`, output `output`, enable `input`.

| item | unit | at | which number |
|---|---|---|---|
| frequency | Hz | | of this number |
| stability | ppm | | all together over the range of temperature |
| aging | ppm | | in the first year |
| waveform | word: cmos clipped-sine lvds lvpecl hcsl | | |
| output_low | xVCC, V | | |
| output_high | xVCC, V | | |
| edge | s | cl | rise time |
| duty | % | | |
| supply_current | A | vcc | without load, or with the load of the table; first line for this frequency |
| standby_current | A | | |
| startup_time | s | | |

### inductor

Power and signal inductors, not coupled. Pins `A`, `B`, `passive`; pads without connection `NC`.

| limit | which number |
|---|---|
| amps | heating current: the lasting one (Irms, IDC2, "heat rating current"); `typical` before `most` if both are printed. If one "rated current" is printed for both effects, that |
| peak-amps | saturation current (Isat, IDC1), same choice |
| volts | operating voltage between the ends |
| ambient | operating temperature; with its own heating if two are printed |

| item | unit | at | which number |
|---|---|---|---|
| inductance | H | | nominal |
| tolerance | % | | |
| resistance | ohm | | direct current resistance |
| saturation_drop | % | | loss of inductance that `peak-amps` stands for |
| heating_rise | C | | warming that `amps` stands for |
| resonance | Hz | | self-resonant frequency |
| shield | word: yes half no | | shielded, half shielded (magnetic glue), open |

### ferrite-bead

Pins `A`, `B`, `passive`.

| limit | which number |
|---|---|
| amps | rated current, at the lowest temperature that is printed |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| impedance | ohm | | at 100 MHz |
| tolerance | % | | |
| impedance_ghz | ohm | | at 1 GHz |
| resistance | ohm | | direct current resistance |
| amps_hot | A | ta | rated current at the highest temperature that is printed |

### choke

Common-mode chokes for signals and supplies. Pins `1A 1B 2A 2B`: winding 1 from the pad with the lowest number; `passive`.

| limit | which number |
|---|---|
| amps | rated current |
| volts | rated voltage |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| impedance | ohm | f | common mode, at 100 MHz, else the frequency of the table |
| inductance | H | | of one winding, if printed |
| resistance | ohm | | direct current resistance of one winding |
| cutoff | Hz | | differential, -3 dB |
| withstand | V | | between the windings |

### fuse

Pins `A`, `B`, `passive`; holders with the names `P1`, `P2`.

| limit | which number |
|---|---|
| amps | rated current |
| volts | rated voltage for **direct** current; for alternating current only if there is no other, and `;ac` cannot be written here, so say it in `notes.md` |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| speed | word: very-fast fast slow very-slow | | as the title says |
| volts_ac | V | | rated voltage for alternating current |
| cold_ohms | ohm | | cold resistance |
| melting | A2s | | nominal melting I²t |
| breaking | A | each v | breaking capacity, each line of the table; `v=125Vac`, `v=32Vdc` |
| opening | s | each load | time to open: `load=200%`; "4 hours least" is `least` 14400, "5 s at most" is `most` 5 |
| drop | V | | voltage drop at the rated current |

### ptc

Fuses that reset themselves. Pins `A`, `B`, `passive`.

| limit | which number |
|---|---|
| amps | hold current at 20 to 25 °C |
| peak-amps | highest fault current that it survives (Imax) |
| volts | highest voltage (Vmax) |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| trip_current | A | | at 20 to 25 °C |
| trip_time | s | itest | `most`, at the test current of the table |
| tripped_power | W | | dissipation while tripped |
| ohms_new | ohm | | smallest resistance before soldering (Rmin) |
| ohms_after | ohm | | largest one an hour after soldering or tripping (R1max) |
| hold | A | each ta | hold current at each temperature of the table |

### connector

Wire to board, board to board, flat cable, terminals, power, USB, sockets for cards, coins and cells. Contacts are `passive`; a contact that
the document calls ground is `ground`; solder tabs and pegs are `no-connect`; the shell of a USB socket is `SHELL`, `passive`. `lands.csv`
is needed. Two things are reckoned here, and `notes.md` says from what: a length that the document prints as a formula of the number of contacts, and, where no
whole `height` is printed, the sum of the steps that are drawn one above the other from the board to the top, a latch included. Contacts in two rows that bear no numbers are counted to and
fro: 1 and 2 face each other.

| limit | which number |
|---|---|
| amps | current of one contact; if the document prints several (standards, sizes of wire, numbers of contacts), the smallest that holds for your number |
| volts | rated voltage; several: the smallest. A test voltage is not one |
| ambient | operating temperature, with the warming by the current if it says so |

| item | unit | at | which number |
|---|---|---|---|
| contacts | x | | contacts that carry current or signals |
| rows | x | | |
| mount | word: surface through press cable | | |
| facing | word: up side | | the way the mating part comes: from above, or along the board |
| first | word: left right | | parts with a single row: where contact 1 lies, seen from above, a lying part with its opening pointing down, an upright one with the larger part of its body below the row; `-` if no contact is marked or there are more rows |
| mates | text | | order number of the housing, plug or socket that goes in, for this number of contacts, the first that is listed |
| crimp | text | | order number of the crimp contact, the first that is listed |
| wire | AWG, mm2 | | size of wire, both ends, of AWG if both are printed; of AWG the smaller number is `least`, although the wire is thicker |
| ratings | A | each norm; v | each rating by a standard: `norm=ul`, `norm=iec`, `norm=vde`; `v` its voltage |
| contact_ohms | ohm | | contact resistance when new |
| withstand | V | | test voltage for a minute, alternating |
| cycles | x | | mating cycles |
| torque | Nm | | terminals with screws |
| strip | mm | | length of the wire without insulation |
| edge | mm | | from the middle of the first contact's row to the edge of the board, for parts that lie at the edge |
| mated_height | mm | | board to board: height of the pair |

### switch

Push buttons, slide, toggle, DIP and limit switches, rotary encoders. Pins as numbered or lettered in the drawing, `passive`; without
letters `A`, `B` for the two sides of a button, `COM`, `NO`, `NC` for change-over contacts. `lands.csv` is needed.

| limit | which number |
|---|---|
| amps | rated current of the contacts for direct current |
| volts | rated voltage for direct current |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| kind | word: button slide toggle dip limit encoder rotary emergency | | |
| poles | x | | |
| positions | x | | |
| momentary | word: yes no | | returns by itself |
| joined | text | | pads that are one piece inside, also while nobody touches it, from the circuit in the drawing, the lower number first: `1-2/3-4` for a button with four legs; `-` if there are none |
| closes | text | | which pads it connects, of joined ones the lowest: `1-3` for that button; of a change-over or slide switch one pair for each position, the one that is drawn first: `2-1/2-3`; of an encoder without its button `A-C/B-C`, by the pads of `pins.csv` |
| force | N | | operating force |
| travel | mm | | until it switches |
| bounce | s | | contact bounce |
| contact_ohms | ohm | | when new |
| open_ohms | ohm | | insulation resistance |
| load_least | A | v | smallest current for which it is made |
| cycles | x | | with the rated load |
| pulses | x | | encoders: pulses in a turn |
| detents | x | | encoders: detents in a turn |

### relay

Pins as numbered in the drawing, `passive`; names `COIL1`, `COIL2`, `COM`, `NO`, `NC`, with `1`, `2` behind for each pole. `COIL1` is the
plus end if the coil has one. `lands.csv` is needed.

| limit | which number |
|---|---|
| amps | rated current of the contact for direct current, resistive load; if a number is printed for the normally open contact, that |
| volts | highest switching voltage for direct current |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| case_x | mm | | where the middle of the case lies, counted to the right from pad 1 of `lands.csv`, seen from the side of the part as there; `-` if no drawing says it |
| case_y | mm | | the same, counted up |
| contact_form | word: 1a 1b 1c 2a 2c | | normally open, normally closed, change-over; how many poles |
| latching | word: yes no | | |
| coil_voltage | V | | nominal voltage of this number |
| coil_ohms | ohm | | at 20 to 25 °C |
| coil_power | W | | |
| pull_in | V, % | | voltage at which it has surely closed |
| drop_out | V, % | | voltage at which it has surely let go |
| coil_most | V, % | | highest lasting coil voltage |
| contact_ohms | ohm | | when new |
| switch_dc | A | v | resistive load at direct voltage |
| switch_ac | A | v | resistive load at alternating voltage |
| operate_time | s | | |
| release_time | s | | |
| load_least | A | v | smallest load |
| cycles_loaded | x | | electrical life at the rated load |
| cycles_free | x | | mechanical life |

### gate-driver: inputs, lockout, chip

For half bridges, three phases and low sides. Pins: supply `power-in`, inputs `input`, outputs, floating supply and its return (`VB VS`, `HB
HS`, `BST SW`) `passive`, dead-time resistor `analog`. The floating pins are written against ground in `absolute`; what counts from the
return is `over-supply`.

| item | unit | at | which number |
|---|---|---|---|
| outputs | x | | |
| arrangement | word: half-bridge three-phase low-side high-side isolated | | `isolated`: each output has a ground of its own, across an isolation |
| control | word: two one | | each output has an input, or one input drives both sides |
| inverted | word: none low all | | which outputs are high while their input is low |
| interlock | word: yes no | | the document promises that both sides are never on together |
| dead_time | s | rdt | dead time that is built in; `rdt` the resistor of the line, `rdt=-` without a pin |
| source_current | A | | peak current out of the output |
| sink_current | A | | peak current into the output |
| pullup_ohms | ohm | | resistance while high |
| pulldown_ohms | ohm | | resistance while low |
| rise_time | s | cl | |
| fall_time | s | cl | |
| delay_on | s | | input to output, turning on, high side if they differ |
| delay_off | s | | turning off, high side if they differ |
| delay_match | s | | |
| boot_lockout_rise | V | | floating supply above which the high side starts |
| boot_lockout_fall | V | | below which it stops |
| boot_lockout_hysteresis | V | | the difference, if printed as such |
| boot_operating | V | | floating supply for which it is made, between the two pins |
| supply_current | A | | quiescent current of the main supply |
| boot_current | A | | quiescent current of one floating supply |
| boot_diode | word: yes no | | it has the bootstrap diode inside |
| boot_diode_voltage | V | each if | its forward voltage |

### h-bridge: inputs, lockout, chip

Bridges for motors that are controlled by pins alone. Pins: motor and logic supply `power-in`, outputs and the common source or sense pin
`passive`, reference and set pins `analog`, fault `open-drain`.

| limit | which number |
|---|---|
| amps | lasting output current of one bridge: recommended conditions (RMS or continuous), else the maximum ratings |
| peak-amps | peak output current of the same tables |

| item | unit | at | which number |
|---|---|---|---|
| bridges | x | | full bridges in the case |
| high_ohms | ohm | | on-resistance of one upper switch, 25 °C, highest supply |
| low_ohms | ohm | | of one lower switch, same line |
| both_ohms | ohm | | of both together, if that is what is printed |
| phase_forward | word: low high | | with an input for the direction (PH, DIR): its level for current from the first output to the second (OUT1 to OUT2); `-` without such an input |
| limit_constant | V | | K of I = K / R, amperes times ohms, for a limit set by a resistor to ground |
| sense_gain | V/V | | for a limit by a shunt: reference voltage over shunt voltage (10 in I = VREF / (10 R)) |
| mirror_ratio | A/A | | current out of the mirror pin (IPROPI) for one ampere of the motor, as printed: `1575 uA/A` |
| trip_current | A | | overcurrent protection |
| trip_delay | s | | |
| retry_time | s | | |
| off_time | s | | fixed off-time of the current limit |
| blank_time | s | | after switching on, how long the current limit does not look |
| dead_time | s | | |
| input_delay | s | | from an input to its output, the longer way if they differ |
| sleep_delay | s | | how long the inputs, or nSLEEP, must be low until it sleeps |
| wake_time | s | | |
| pwm_most | Hz | | highest frequency at the inputs |
| supply_current | A | | motor supply, on, no load |
| sleep_current | A | | motor supply, asleep |
| diode_voltage | V | if | of the diodes at the outputs |
| fault_low | V | isink | low level of the fault pin |

### three-phase: enable, lockout, inputs, chip

Three half bridges with their transistors in one case, whether the firmware switches them or the chip turns the motor by itself. Pins: motor and logic supply `power-in`, outputs and the sources of the
lower transistors `passive`, outputs of its own supplies `power-out`, measured currents and set pins `analog`, fault and speed `open-drain` or `output`.

| limit | which number |
|---|---|
| amps | lasting output current of one phase (RMS) |
| peak-amps | highest output current of one phase |

| item | unit | at | which number |
|---|---|---|---|
| control | text | | `six/three/hall/sensorless/i2c/spi`: by six or by three inputs, by Hall sensors, by itself; those that it understands |
| commutation | word: none block sine field | | what the chip does by itself |
| high_ohms | ohm | | one upper switch, 25 °C, highest supply |
| low_ohms | ohm | | |
| both_ohms | ohm | | of both together, if that is what is printed |
| current_gain | V/A | each gain | of the measured current at its pin: `gain=` the name of the setting, `gain=-` if there is one |
| current_error | % | | |
| sense_gain | V/V | each gain | of an amplifier for a shunt outside |
| trip_current | A | | overcurrent protection; the lowest setting |
| trip_delay | s | | |
| retry_time | s | | |
| dead_time | s | | |
| input_delay | s | | |
| pwm_most | Hz | | |
| speed_most | Hz | | highest electrical frequency of a chip that turns the motor by itself |
| wake_time | s | | |
| supply_current | A | | motor supply, on, outputs not switching |
| sleep_current | A | | |
| fault_low | V | isink | |

### charger: enable, lockout, chip

Chargers for lithium cells that need no firmware. Pins: input `power-in`, cell `power-out` (also a pin that both charges and feeds), system
output `power-out`, status `open-drain` or `output`, set, timer and thermistor pins `analog`.

| limit | which number |
|---|---|
| amps | highest charge current that can be set: recommended conditions, else the typical current of the characteristics at the smallest resistor, else the first page |

| item | unit | at | which number |
|---|---|---|---|
| topology | word: linear switching | | |
| cells | x | | in series |
| charge_voltage | V | | regulated voltage of this number |
| current_constant | V, A | | K of I = K / R, amperes times ohms (`AΩ`, written in V), only if the formula has this form |
| charge_current | A | each rset | for each resistor that the table prints |
| slow_threshold | V, % | | voltage of the cell below which it charges slowly (trickle, precharge), or its share of the charge voltage, as printed |
| slow_current | A, % | rset | that slow current, or its share of the full one; `rset` the resistor of the line, the first if there are several |
| end_current | A, % | rset | current at which the charge ends, or its share |
| again_threshold | V, % | | voltage at which it charges again, its share of the charge voltage, or how far below it, as printed |
| pass_ohms | ohm | | resistance of the pass transistor |
| dropout | V | iout | if that is printed instead |
| regulation_temperature | C | | junction temperature at which it gives less |
| timer | s | | safety timer of the fast charge |
| supply_current | A | | own current while charging |
| standby_current | A | | own current after the end of the charge |
| battery_drain | A | | current out of the cell with the input gone |
| cold_threshold | V, % | | voltage at the thermistor pin above which it is too cold, or its share of the supply |
| hot_threshold | V, % | | below which it is too hot |
| status_low | V | isink | low level of the status pin |
| feeds_system | word: yes no | | it has an output of its own for the device beside the cell |
| input_capacitor | F | | |
| output_capacitor | F | | |

### cell-protector: chip

Pins: supply `power-in`, gate outputs `output`, the pin that measures behind the transistors `analog`; with transistors inside their ends
`passive`. Numbers are those of the version in the order number.

| limit | which number |
|---|---|
| amps | with transistors inside: lasting current; else `-` |

| item | unit | at | which number |
|---|---|---|---|
| cells | x | | in series |
| switch | word: inside outside | | the two transistors |
| full | V | | overcharge detection |
| full_release | V | | overcharge release |
| full_delay | s | | |
| empty | V | | overdischarge detection |
| empty_release | V | | overdischarge release |
| empty_delay | s | | |
| discharge_trip | V, A | | overcurrent while discharging |
| discharge_delay | s | | |
| short_trip | V, A | | short circuit |
| short_delay | s | | |
| charge_trip | V, A | | overcurrent while charging, without sign |
| charge_delay | s | | |
| on_ohms | ohm | | transistors inside, both together |
| supply_current | A | | normal operation |
| empty_current | A | | power-down after overdischarge |
| flat_charging | word: yes no | | a cell of 0 V may be charged |
| output_high_ohms | ohm | | of a gate output towards the supply |
| output_low_ohms | ohm | | of a gate output downwards |

### can: inputs, chip

Pins: `TXD` `input`, `RXD` `output`, `CANH`, `CANL` `analog`, mode pins `input`, `VCC`, `VIO` `power-in`. `max` is that of RXD, and of the
bus pins if the recommended conditions print it. The limit between the two bus pins is `over-supply` of CANH, counted from CANL.

| limit | which number |
|---|---|
| esd-bus | CANH and CANL |

| item | unit | at | which number |
|---|---|---|---|
| data_rate | bit/s | | highest rate that is promised for the data phase |
| modes | word: silent standby sleep shutdown none | | what the mode pin chooses besides normal |
| dominant_h | V | | CANH while dominant, 50 to 65 Ω |
| dominant_l | V | | CANL while dominant |
| dominant_difference | V | | differential output while dominant, 45 or 50 to 65 Ω |
| recessive | V | | CANH and CANL while recessive, no load |
| recessive_difference | V | | differential output while recessive, no load |
| receiver_threshold | V | | differential threshold in normal mode |
| receiver_hysteresis | V | | |
| common_range | V | | bus voltages at which the receiver works |
| bus_ohms | ohm | | common-mode input resistance of one bus pin |
| bus_leakage | A | | with the supply gone |
| bus_short | A | | short-circuit current while dominant, without sign, CANH |
| delay_dominant | s | | TXD to bus, dominant |
| delay_recessive | s | | TXD to bus, recessive |
| delay_receive_dominant | s | | bus to RXD, dominant |
| delay_receive_recessive | s | | bus to RXD, recessive |
| loop_delay | s | | TXD to RXD; recessive to dominant if there are two lines |
| dominant_timeout | s | | |
| bus_capacitance | F | | of one bus pin |
| current_dominant | A | | VCC, dominant, 60 Ω |
| current_recessive | A | | VCC, recessive |
| current_standby | A | | VCC, standby or silent, the lower one |
| io_current | A | | VIO, dominant |
| lockout | V | | supply below which it lets go of the bus |

### rs485: inputs, chip

Also RS-422. Pins: `D`/`DI` `input`, `R`/`RO` `output`, `DE`, `RE` `input`, bus pins `analog`. `max` is that of the receiver output and of
the bus pins, if the recommended conditions print it.

| limit | which number |
|---|---|
| esd-bus | bus pins |

| item | unit | at | which number |
|---|---|---|---|
| duplex | word: half full | | |
| data_rate | bit/s | | |
| auto_direction | word: yes no | | it switches its driver on by itself |
| driver_difference | V | | differential output with 54 Ω |
| driver_common | V | | common-mode output |
| driver_short | A | | short-circuit current, without sign |
| driver_delay | s | | |
| driver_enable | s | | from disabled to driving, receiver on |
| driver_disable | s | | |
| receiver_rise | V | | differential threshold, rising |
| receiver_fall | V | | falling |
| receiver_hysteresis | V | | |
| receiver_delay | s | | |
| idle_high | word: yes no | | a bus that nobody drives, open, shorted and terminated, reads high |
| common_range | V | | bus voltages at which it works |
| unit_load | x | | share of a unit load: `0.125`; "256 nodes" is 0.125, "128" 0.25, "32" 1 |
| bus_current | A | each vbus | input current of a bus pin |
| current_both | A | | driver and receiver on, no load |
| current_receiver | A | | receiver on, driver off |
| current_off | A | | shutdown |

### rs232: inputs, chip

Pins: logic inputs `input`, receiver outputs `output`, receiver inputs `input`, driver outputs, pump capacitors, `V+`, `V-` `analog`. In the
block `inputs` only the logic side.

| limit | which number |
|---|---|
| esd-bus | lines to the outside |

| item | unit | at | which number |
|---|---|---|---|
| drivers | x | | |
| receivers | x | | |
| data_rate | bit/s | | |
| driver_swing | V | | output with 3 kΩ, `least` and `typical`, without sign |
| driver_short | A | | short-circuit current |
| receiver_rise | V | vcc | threshold, rising |
| receiver_fall | V | vcc | threshold, falling |
| receiver_ohms | ohm | | |
| pump_capacitor | F | vcc | first line of the table of capacitors |
| supply_current | A | | on, no load |
| shutdown_current | A | | |

### lin: inputs, chip

Pins: battery `power-in`, `LIN`, `RXD` `open-drain` if the document says so, `TXD`, enable, wake `input`, `INH` `output`.

| limit | which number |
|---|---|
| esd-bus | LIN |

| item | unit | at | which number |
|---|---|---|---|
| data_rate | bit/s | | |
| dominant | V | vbat | bus level while dominant |
| threshold_dominant | xVCC | | receiver, dominant; share of the battery |
| threshold_recessive | xVCC | | receiver, recessive |
| slave_ohms | ohm | | pull-up inside |
| short_current | A | | |
| dominant_timeout | s | | |
| receiver_delay | s | | |
| current_recessive | A | | normal mode, bus recessive |
| current_dominant | A | | normal mode, bus dominant |
| current_standby | A | | |
| current_sleep | A | | |

### hall-switch: chip

Switches and latches for a magnetic field. Pins: supply `power-in`, output `output` or `open-drain`. A south pole at the marked side counts
as positive.

| limit | which number |
|---|---|
| amps | output current of the maximum ratings |

| item | unit | at | which number |
|---|---|---|---|
| kind | word: unipolar omnipolar latch | | one pole switches it, either pole, or south on and north off |
| output | word: open-drain push-pull | | |
| active | word: low high | | level of the output near the magnet |
| operate | T, G | | operate point BOP; of a part for either pole that of the south pole |
| release | T, G | | release point BRP |
| hysteresis | T, G | | |
| axis | word: through along | | it feels the field through its face, or along it |
| output_low | V | isink | |
| period | s | | how often it looks, for parts that sleep in between; if a frequency is printed, that in Hz stands in `rate` |
| rate | Hz | | sampling frequency or bandwidth |
| supply_current | A | vcc | average, highest supply printed |
| supply_peak | A | | while it looks |
| startup_time | s | | |

### hall-linear: chip

Pins: supply `power-in`, output `analog`.

| limit | which number |
|---|---|
| amps | output current of the recommended conditions |

| item | unit | at | which number |
|---|---|---|---|
| poles | word: both one | | the output goes both ways from the middle, or only up |
| sensitivity | V/T, V/G | each vcc | |
| rest | V, xVCC | each vcc | output without a field |
| rest_drift | V | | over temperature or life, as printed |
| range | T, G | each vcc | linear range |
| linearity | % | | error over the range |
| ratiometric | word: yes no | | the output goes with the supply |
| swing_low | V | | lowest output |
| swing_high | V | | highest output, counted from the supply, without sign |
| bandwidth | Hz | | |
| noise | V, T, G | | as printed: rms or peak to peak, say which behind `;` |
| temperature_coefficient | %/C | | of the sensitivity |
| supply_current | A | | |
| startup_time | s | | |

### angle-sensor: inputs, chip

The angle of a magnet over the chip, told as a voltage (also as sine and cosine, or PWM). Pins: supply `power-in`, analog output `analog`,
digital output `output`.

| limit | which number |
|---|---|
| amps | output current of the recommended conditions |

| item | unit | at | which number |
|---|---|---|---|
| tells | word: voltage sine pwm | | |
| turn | deg | | angle for which the output runs once through its range |
| output_low | V, xVCC, % | | lowest output |
| output_high | V, xVCC, % | | highest output |
| resolution | bit | | |
| linearity | deg | | largest error with the magnet in place |
| noise | deg | | |
| field | T, G | | field that the magnet has to make at the chip |
| gap | mm | | distance of the magnet that is recommended |
| die_depth | mm | | the sensing point below the top of the case |
| delay | s | | |
| update | Hz | | |
| supply_current | A | | |
| startup_time | s | | |

### optocoupler

Pins of couplers with a transistor `A`, `K`, `C`, `E`, `B`, `passive`; with several channels a number behind; with a logic or gate output:
supply `power-in`, ground `ground`, output `open-drain` or `output`, the light `A`, `K` `passive`.

| limit | which number |
|---|---|
| max | A: forward current of the light; C: collector current; VO: output current, all for good |
| volts | collector to emitter; with logic output the highest supply |
| watts | of the whole part |
| ambient | |
| junction | |
| esd-hbm | |

| item | unit | at | which number |
|---|---|---|---|
| channels | x | | |
| output | word: transistor darlington open-collector push-pull triac | | |
| transfer | % | each if; vce | current transfer ratio, for the rank in the order number |
| transfer_over_current | x | each if; curve 10% | from the typical curve of the transfer ratio over the current of the light: its share of what the curve has at the first `if` of `transfer`, at 0.5, 1, 2, 10, 20 and 50 mA, as far as the curve goes; one line with `if=-` and `-` if there is no such curve |
| transfer_over_temperature | x | each t; curve 10% | from the typical curve of the transfer ratio or of the collector current over the temperature: its share of what it has at 25 °C, at -40, 0, 50, 75 and 100 °C, as far as the curve goes; `t=-` and `-` if there is none |
| light_voltage | V | if | forward voltage of the light |
| light_curve | V | each if; curve 5% | typical curve at 25 °C: at 1 mA, 5 mA and 20 mA |
| light_reverse | V | | highest reverse voltage of the light |
| light_threshold | A | | logic outputs: current that surely switches |
| saturation | V | if ic | |
| dark_current | A | vce | |
| rise_time | s | rl | |
| fall_time | s | rl | |
| fall_time_weak | s | curve 20% | transistor and darlington: typical fall time with 10 kohm, from the drawing of the switching times over the load; `-` if there is none |
| delay_on | s | | logic outputs |
| delay_off | s | | logic outputs |
| peak_current | A | | gate drivers: `least` peak output current |
| supply_voltage | V | | logic outputs: `least` and `most` supply |
| supply_current | A | | logic outputs |
| common_mode | V/s | | common-mode transient immunity |
| isolation | V | | test voltage for a minute, rms |
| working_voltage | V | | highest lasting working voltage, as printed (peak or rms, say which behind `;`) |
| creepage | mm | | |

### digital-isolator: inputs, chip

Pins: both supplies `power-in`, both grounds `ground`, inputs `input`, outputs `output`, two-wire lines `open-drain`.

| item | unit | at | which number |
|---|---|---|---|
| forward | x | | channels from side 1 to side 2 |
| back | x | | channels from side 2 to side 1 |
| both_ways | x | | channels that go both ways |
| rest_level | word: high low | | output while the other side has no supply |
| data_rate | bit/s | | |
| delay | s | vcc | propagation delay at the highest supply printed |
| distortion | s | | pulse width distortion, same line |
| output_low | V | isink | |
| output_high | V | isource | how far below the supply |
| current_1 | A | rate | side 1, all channels together, at 1 Mbit/s or the lowest rate printed, highest supply |
| current_2 | A | rate | side 2, same line |
| common_mode | V/s | | |
| isolation | V | | withstand voltage for a minute, rms, of your case |
| working_voltage | V | | highest lasting working voltage, rms, of your case |
| creepage | mm | | of your case |

### cell

Batteries of one cell, and small packs with a plug. Pins `PLUS` `power-out`, `MINUS` `passive`; pads are `1` and `2`. `case.csv`: a round
cell has its length as `body_across` and its diameter as `body_along` and `height`; a coin lies flat, its diameter as `body_across` and `body_along`; a flat one length, width and thickness in this order. No
`lands.csv`.

| limit | which number |
|---|---|
| amps | highest lasting discharge current |
| peak-amps | highest pulse current |
| ambient | while discharging |

| item | unit | at | which number |
|---|---|---|---|
| chemistry | word: li-ion li-polymer lifepo4 lithium-primary alkaline nimh | | |
| nominal_voltage | V | | |
| capacity | Ah | rate | `least` and `typical` as printed, at the slowest rate printed: `rate=0.2C` or `rate=500mA` |
| charge_voltage | V | | |
| charge_current | A | | `typical`: standard, `most`: highest |
| cutoff_voltage | V | | |
| ac_ohms | ohm | | impedance at 1 kHz |
| dc_ohms | ohm | | direct current resistance, if printed |
| discharge_curve | V | each used; rate curve 2% | curve at 25 °C and the slowest rate, after 0, 20, 40, 60, 80 and 100 % of its capacity is used: `used=20%` |
| charge_ambient | C | | temperature while charging, both ends |
| cycles | x | | |
| mass | g | | |
| protection | word: yes no | | it has a protection circuit |
| plug | text | | order number or name of the plug at its leads |

### motor

Motors with brushes, with or without a gear, also vibration motors. Pins `M1`, `M2` `passive`, an encoder with the names of the document;
pads are counted in the order in which the document lists the wires. No `lands.csv`. `differs` takes the names of `values.csv`: `nominal_voltage=6V gear_ratio=99 stall_current=3A`. Torques in kg·mm are written in `kgcm`, a tenth of the number. Where the gear and the motor have two diameters, the larger one counts; the `pitch` is that of the terminals, or of the plug at the end of the wires. In `case.csv` the frame or the diameter stands both as `body_across` and as `body_along`, the length without the shaft as `height` (added up where it is drawn in pieces, and `notes.md` says from what), and as `pads` the wires or contacts.

| limit | which number |
|---|---|
| volts | nominal voltage, or the highest that is allowed if printed |
| amps | current at the rated load, or the highest lasting current |
| peak-amps | stall current at the nominal voltage |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| nominal_voltage | V | | |
| free_speed | rpm | | without load, at the shaft that comes out |
| free_current | A | | |
| rated_torque | Nm, N | | at the rated load, as printed |
| rated_speed | rpm | | |
| rated_current | A | | |
| stall_torque | Nm, N | | |
| stall_current | A | | |
| torque_most | Nm, N | | highest torque the gear may be loaded with, the lasting one if both are printed |
| resistance | ohm | | between the terminals |
| inductance | H | | |
| torque_constant | Nm/A | | |
| speed_constant | rpm/V | | |
| rotor_inertia | gcm2, kgm2 | | of the rotor |
| gear_ratio | x | | as exact as it is printed |
| gear_efficiency | % | | |
| encoder_pulses | x | | pulses of one channel in one turn of the motor's own shaft |
| encoder_supply | V | | |
| start_voltage | V | | lowest voltage at which it surely turns |
| mass | g | | |
| diameter | mm | | |
| length | mm | | body with the gear, without the shaft |
| shaft_diameter | mm | | |
| shaft_length | mm | | |

### brushless

Motors with three wires. Pins `U`, `V`, `W` `passive`, Hall sensors with the names of the document. No `lands.csv`. In `case.csv` the frame or the diameter stands both as `body_across` and as `body_along`, the length without the shaft as `height` (added up where it is drawn in pieces, and `notes.md` says from what), and as `pads` the wires or contacts.

| limit | which number |
|---|---|
| volts | nominal or highest voltage |
| amps | highest lasting current, as printed; whether rms, peak or of the supply goes behind `;` in `rated_current` |
| peak-amps | highest current for a moment |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| nominal_voltage | V | | |
| pole_pairs | x | | half of the magnets |
| slots | x | | |
| winding | word: star delta | | |
| resistance | ohm | between | `between=wires` or `between=phase` (one wire to the star point), as printed |
| inductance | H | between | same |
| speed_constant | rpm/V | | KV |
| torque_constant | Nm/A | | as printed |
| free_current | A | v | |
| rated_torque | Nm | | |
| rated_speed | rpm | | |
| free_speed | rpm | | without a load |
| step | word: UV UW VW VU WU WV | halls | where the plus and the minus of the supply lie for each word of the sensors, H1 first: `halls=101` |
| rated_current | A | | |
| peak_torque | Nm | | |
| cogging | Nm | | |
| rotor_inertia | gcm2, kgm2 | | |
| hall | word: yes no | | it has Hall sensors |
| thermal | C/W | | winding to ambient |
| mass | g | | |
| diameter | mm | | |
| length | mm | | without the shaft |
| shaft_diameter | mm | | a hollow one: its inner diameter, and say so |

### fan

Pins in the order of the wires: `MINUS` `ground`, `PLUS` `power-in`, `TACH` `open-drain`, `PWM` `input`. No `lands.csv`. `case.csv`: width
as `body_across` and `body_along`, thickness as `height`.

| limit | which number |
|---|---|
| volts | highest operating voltage |
| amps | highest current, at the nominal voltage |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| nominal_voltage | V | | |
| voltage_range | V | | `least` and `most` |
| start_voltage | V | | |
| current | A | | |
| power | W | | |
| speed | rpm | | nominal, at full voltage |
| airflow | m3/h | | largest; `CFM` is written `CFM`, as printed |
| pressure | Pa, mmH2O, inH2O | | largest static pressure, as printed |
| noise | dB | | |
| tach_pulses | x | | pulses in a turn |
| pwm_frequency | Hz | | |
| life | h | | |
| mass | g | | |
| hole_distance | mm | | between two screw holes along a side |

### pump

Small pumps for air and water, driven by a motor with brushes, three wires or a piezo. Pins `PLUS`, `MINUS` `passive` (`power-in` and
`ground` if electronics are inside). No `lands.csv`.

| limit | which number |
|---|---|
| volts | highest operating voltage |
| amps | highest current |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| principle | word: diaphragm peristaltic centrifugal gear piezo | | |
| medium | word: air water both | | |
| nominal_voltage | V | | |
| free_current | A | | without back pressure |
| loaded_current | A | | at the highest pressure |
| flow | l/min | | without back pressure |
| pressure | Pa, bar | | highest |
| suction | Pa, bar | | highest vacuum, without sign |
| start_voltage | V | | |
| noise | dB | | |
| life | h | | |
| mass | g | | |
| tube | mm | | outer diameter of the connection |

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
| ripple | A | f t | permissible ripple current, rms, at the frequency and temperature of the table; the highest frequency of the table. It stands in `typical`: "permissible" and "rated" are no "max" |
| ripple_low | A | f t | the same at 100 or 120 Hz, only if it is printed in amperes |
| ripple_factor | x | each f | factors by which the ripple changes with the frequency, for this capacitance. A column for two frequencies, "50, 60 Hz", gives two lines, and "100 kHz or more" is `f=100kHz` |
| leakage | A | after | as a number, at rated voltage; the formula `0.01 CV` is reckoned here, for your number |
| surge | V | | surge voltage |
| life | h | t | endurance with ripple at the highest temperature, in `typical`; how exactly the test keeps to it ("+72 h") is not asked |
| diameter | mm | | of the can, a tolerance reckoned as in `case.csv` |
| vent | word: yes no | | the can of this number has a vent (pressure relief): often only the larger ones have |

### current-sense-amplifier: enable, chip

Amplifiers for the voltage across a shunt. Pins: shunt inputs `analog`, `IN+` and `IN-` as the document names them; output and reference
`analog`; supply `power-in`. A shunt inside the case has its ends as `passive`. The range of the inputs against ground stands in
`common_low` and `common_high`, not once more under `operating`.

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

### bus-sensor: inputs, chip

Chips that feel something and are asked for it over a bus: motion, angle, pressure, distance, light, warmth, moisture, force. Pins: supplies `power-in`, the
lines of the bus as they drive (`SDA` `open-drain` if only I2C uses it, `bidir` if SPI does, too), interrupts as the document says, electrodes and bridges `analog`. A sensor on a small
board with a plug is read here, too; its pads are the contacts of the plug in their order, and it has no `lands.csv`.

What is felt is named by `what`: `acceleration` (unit `x`, multiples of the earth's pull), `rotation` (`deg/s`), `field` (`T`, `G`), `angle` (`deg`), `pressure` (`Pa`, `bar`), `distance` (`mm`), `light` (`lx`),
`temperature` (`C`), `humidity` (`%`), `force` (`N`), `voltage` (`V`), `current` (`A`), `gas` (`ppm`). A chip has a `what` for everything that it gives as a value of its own: also the
temperature that it measures beside, and an angle that it reckons out of the field.

| item | unit | at | which number |
|---|---|---|---|
| bus | text | | the buses it speaks, in this order, with a stroke between them: `i2c/i3c/spi/uart/ssi/abz/pwm/can` |
| address | text | | its addresses for I2C, of seven bits, hexadecimal, the lowest first: `0x6a/0x6b`; `-` without I2C |
| identity | text | | register that tells which chip it is, and what stands in it after the start: `0x0f=0x70`. If some of its bits are open, the register of the maker; `-` if that is open, too, or missing |
| bus_clock | Hz | each bus | highest clock: `bus=i2c` |
| range | x, deg/s, T, G, deg, Pa, bar, mm, lx, C, %, N, V, A, ppm | each what | the widest range that can be chosen: both ends, `least` and `most`, of a turn 0 and 360; a single number stands under `most` alone, also one that is the same both ways (`±80 mT`) |
| resolution | bit | each what | |
| sensitivity | text | each what; range | what one step means, at the narrowest range, as printed with its unit, whichever way round: `0.061mg/LSB`, `820LSB/mT` |
| error | x, deg/s, T, G, deg, Pa, mm, lx, C, %, N, V, A, ppm | each what; range | accuracy, or the error at zero if only that is printed (say which behind `;`); of the field the error of the sensitivity; `-5` and `5` by rule 4 |
| noise | x, deg/s, T, G, deg, Pa, mm, lx, C, %, N, V, A, x/Hz, ppm | each what; rate | as a number of its own (rms); densities are for `noise_density`. `rate` only if the same line names it, else `-` |
| noise_density | text | each what | as printed, with its unit: `60ug/rtHz`, `0.004dps/rtHz` |
| rate | Hz | each what | highest rate of new values |
| supply_current | A | each mode | the lines of the table for the normal, the low power and the sleeping mode: `mode=normal`, `mode=low`, `mode=sleep`; with several sensors inside all of them on. `low` is the mode that measures now and then, and of several lines the first that is printed |
| startup_time | s | | from the supply to the first value or to the first answer |
| field_of_view | deg | | of what looks |
| cable | text | | order number or name of the plug at a sensor on a board |

### adc: inputs, chip

Converters from a voltage to a number, also those for a bridge of strain gauges. Pins: supplies `power-in`, inputs and references `analog`.

| item | unit | at | which number |
|---|---|---|---|
| bus | text | | as `bus-sensor` |
| address | text | | as `bus-sensor` |
| bus_clock | Hz | each bus | |
| channels | x | | inputs against ground; if it has only pairs, the pairs |
| pairs | word: yes no | | it can take the difference of two inputs |
| bits | bit | | |
| rate | Hz | | highest and lowest rate of samples |
| gain | x | | lowest and highest gain |
| range | V | gain | widest range at the input |
| reference_voltage | V | | of the reference inside |
| reference_drift | ppm/C | | |
| noise | V | gain rate | noise at the input (rms) at the highest gain and the lowest rate |
| offset | V | gain | |
| gain_error | % | gain | |
| linearity | %, x, ppm | | integral error; counts are `x` |
| input_ohms | ohm | gain | |
| input_current | A | | |
| bridge_supply | V | | voltage that it gives to a bridge |
| supply_current | A | each mode | `mode=normal`, `mode=sleep` |
| startup_time | s | | |

### force-sensor

Load cells, beams, buttons and films that change with a force; without a chip. Pins: `E+ E- S+ S-` `passive` and in this order, whatever the colours of the wires, the shield as `SHIELD`; a film
has `P1` and `P2`. No `lands.csv`; of `case.csv` length, width and height as with a cell.

| limit | which number |
|---|---|
| volts | highest supply of the bridge |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| kind | word: bridge film | | |
| rated | N, g, kg, Nm | | rated load; kilograms are `kg` |
| sensitivity | V/V | | output at the rated load for each volt of supply |
| zero | V/V, % | | output without load |
| linearity | % | | |
| hysteresis | % | | |
| repeatability | % | | |
| creep | % | t | |
| zero_drift | %/C | | |
| span_drift | %/C | | |
| supply | V | | recommended supply |
| input_ohms | ohm | | |
| output_ohms | ohm | | |
| insulation_ohms | ohm | | |
| safe_load | % | | of the rated load |
| breaking_load | % | | |
| film_curve | ohm | each force; curve 10% | resistance of a film over the force, for each force that the table prints or the curve marks |
| colours | text | | colours of the wires of `E+ E- S+ S-`: `red/black/green/white` |
| cable_length | m | | |
| mass | g | | |

### display

Panels of glass and modules with a cable or a plug. Pins: the contacts of its cable in their order, supplies `power-in`, pins for the capacitors and coils of its own supplies `analog`, the lights behind it
`passive`. `case.csv`: `pitch` is that of its contacts, `body_across` the height of the glass seen upright as the document draws it, `body_along` its width, `height` the thickness. No `lands.csv`; `plug` names what goes on the board.

| limit | which number |
|---|---|
| absolute | each supply |
| operating | each `power-in` |
| ambient | operating temperature |

| item | unit | at | which number |
|---|---|---|---|
| technology | word: paper oled tft segment memory | | |
| diagonal | in, mm | | |
| columns | x | | pixels side by side |
| rows | x | | pixels one above the other |
| colours | x | | black and white is 2; paper with red or yellow 3 or 4 |
| controller | text | | the chip on the glass |
| bus | text | | `spi/i2c/parallel/rgb/mipi`, those that come out |
| bus_clock | Hz | each bus | |
| view_across | mm | | active area, across as `body_across` |
| view_along | mm | | |
| contacts | x | | of the cable |
| plug | text | | socket for the board that the document names |
| cable_length | mm | | from the edge of the glass to the end of the cable |
| supply_current | A | each mode | the lines of the table: `mode=normal`, `mode=update` for paper, `mode=sleep` |
| update_time | s | each mode | paper: for a whole picture `mode=full`, for a part `mode=part`, quickly `mode=fast` |
| update_energy | J | | paper, if printed |
| retention | h | | how long paper keeps its picture, or after what time a new one is asked for |
| light_forward | V | if | voltage of the light behind it, all lamps as they come out |
| light_amps | A | | |
| brightness | cd/m2 | | |
| contrast | x | | |
| view_angle | deg | | |
| life | h | | until half of its brightness, or updates |
| mass | g | | |

### memory: inputs, chip

Flash, EEPROM, FRAM, static and pseudostatic RAM with a serial bus.

| item | unit | at | which number |
|---|---|---|---|
| technology | word: nor nand eeprom fram sram psram | | |
| size | bit | | `Mbit` is 1048576 bit in a memory: write `128x` and behind `;` the unit that the document prints |
| bus | text | | `i2c/spi/dual/quad/octal/wire` |
| address | text | | as `bus-sensor` |
| identity | text | | what it answers to the question who it is, hexadecimal: `ef4018` |
| bus_clock | Hz | each bus; vcc | highest clock, `bus=spi` for the slow way to read (command 03) and `bus=quad` for the fastest |
| page | x | | bytes that are written at once |
| sector | x | | bytes that are erased at once, the smallest |
| write_time | s | | a page |
| erase_time | s | | a sector |
| chip_erase_time | s | | |
| endurance | x | | |
| retention | h | | years as they are printed behind `;`, 20 years are `175200` |
| wake_time | s | | |
| supply_current | A | each mode | `mode=read`, `mode=write`, `mode=standby`, `mode=sleep` |

### audio-amplifier: enable, chip

| item | unit | at | which number |
|---|---|---|---|
| channels | x | | |
| class | word: ab d g | | |
| input | word: analog differential i2s pdm | | |
| bridge | word: yes no | | both ends of the speaker are driven |
| power | W | each load; vcc thd | for each line of the table with the highest distortion up to 10 %: `load=4ohm vcc=5V thd=10%` |
| gain | dB | each gain | for each that can be chosen: `gain=` the name of the setting, `gain=-` if there is one |
| load_least | ohm | | |
| input_ohms | ohm | | |
| input_full | V | | input for the full output, if printed |
| noise | V | | at the output, without signal |
| signal_to_noise | dB | | |
| distortion | % | f | the first line |
| efficiency | % | load | |
| supply_rejection | dB | f | |
| offset | V | | at the output |
| switching_frequency | Hz | | |
| sample_rate | Hz | | both ends |
| supply_current | A | vcc | on, without signal and load |
| shutdown_current | A | | |
| startup_time | s | | |
| trip_current | A | | |

### microphone: inputs, chip

| item | unit | at | which number |
|---|---|---|---|
| output | word: analog pdm i2s tdm | | |
| sensitivity | dB, V/Pa | | at 94 dB and 1 kHz, as printed |
| signal_to_noise | dB | | |
| overload | dB | | sound at which the distortion reaches 10 % |
| clock | Hz | each mode | both ends, `mode=normal`, `mode=low` |
| output_ohms | ohm | | |
| bandwidth | Hz | | both ends of the flat part, if printed |
| sound_port | word: top bottom | | |
| supply_current | A | each mode | `mode=normal`, `mode=low`, `mode=sleep` |
| startup_time | s | | |

### usb-power: inputs, chip

Chips that ask a USB-C plug for power or give it there. Pins: what touches the bus `power-in` or `power-out`, `CC1` and `CC2` `analog`, gates of transistors outside `passive`.

| item | unit | at | which number |
|---|---|---|---|
| role | word: sink source dual | | |
| delivery | word: yes no | | it speaks Power Delivery, and not only reads the resistors |
| profile | V | | highest voltage that it can ask for or offer |
| profile_amps | A | | highest current that it can ask for or offer |
| watts_most | W | | as printed |
| programmable | word: yes no | | it takes the programmable supply (PPS) |
| chosen_by | word: pins resistor bus memory fixed | | how one says which voltage |
| bus | text | | as `bus-sensor` |
| address | text | | |
| cc_withstand | V | | what `CC1` and `CC2` bear |
| gate_voltage | V | | how far it lifts the gate of a transistor above the bus |
| good_low | V | isink | low level of the pin that tells of success |
| supply_current | A | each mode | `mode=normal`, `mode=sleep` |
| dead_battery | word: yes no | | a sink that gets its power from the bus without any other supply |

### stepper

Stepper motors. Pins `A+ A- B+ B-` `passive`, in this order, whatever the colours of the wires. No `lands.csv`. In `case.csv` the frame or the diameter stands both as `body_across` and as `body_along`, the length without the shaft as `height` (added up where it is drawn in pieces, and `notes.md` says from what), and as `pads` the wires or contacts.
A motor whose wires can be joined in more than one way is read for the coils of a phase in series, if the table has it, else for the first way.

| limit | which number |
|---|---|
| amps | rated current of one phase |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| step | deg | | |
| phases | x | | |
| holding_torque | Nm | | |
| detent_torque | Nm | | |
| resistance | ohm | | of one phase |
| inductance | H | | of one phase |
| rotor_inertia | gcm2, kgm2 | | |
| pull_out_curve | Nm | each speed; v i curve 5% | highest torque over the speed in turns a minute, at the speeds that the curve marks: `speed=300rpm v=24V`; of several curves the first of the legend |
| gear_ratio | x | | |
| lead | mm | | a spindle: way for one turn |
| wires | x | | |
| colours | text | | colours of the wires of `A+ A- B+ B-`, English words in full: `black/green/red/blue` |
| frame | mm | | edge of the square |
| length | mm | | without the shaft |
| shaft_diameter | mm | | |
| shaft_length | mm | | |
| holes | mm | | from one screw to the next along the edge |
| mass | g | | |

### stepper-driver: enable, lockout, inputs, chip

| limit | which number |
|---|---|
| amps | lasting current of one phase (RMS) |
| peak-amps | highest current of one phase |

| item | unit | at | which number |
|---|---|---|---|
| control | text | | `step/uart/spi/phase`, those that it understands |
| microsteps | x | | finest step, of one whole |
| high_ohms | ohm | | one upper switch, 25 °C |
| low_ohms | ohm | | |
| both_ohms | ohm | | of both together, if that is what is printed |
| limit_constant | V | | K of I = K / R, for a limit set by a resistor; the formula behind `;` in a few signs |
| sense_voltage | V | | highest voltage of the shunt |
| chop_frequency | Hz | | |
| step_rate | Hz | | highest rate of steps at its pin |
| step_high | s | | shortest pulse |
| step_low | s | | |
| direction_setup | s | | from the change of the direction to the step |
| trip_current | A | | |
| wake_time | s | | |
| supply_current | A | each mode | `mode=normal`, `mode=sleep` |
| stall | word: yes no | | it feels that the motor is blocked |
| fault_low | V | isink | |

### servo

Drives with motor, gear, sensor and electronics in one case. Pins: the contacts of its plug in their order. No `lands.csv`.

| limit | which number |
|---|---|
| operating | its supply |
| amps | highest lasting current, if printed |
| peak-amps | current while it is blocked |
| ambient | |

| item | unit | at | which number |
|---|---|---|---|
| bus | text | | `pwm/ttl/rs485/can`, those that it understands |
| baud | bit/s | | lowest and highest |
| stall_torque | Nm | each v | for each supply that is printed |
| free_speed | rpm, deg/s | each v | |
| free_current | A | each v | |
| stall_current | A | each v | |
| rated_torque | Nm | | for good |
| rated_speed | rpm | | |
| rated_current | A | | |
| torque_curve | rpm | each torque; v curve 5% | speed over the torque, at the torques that the curve marks: `torque=1Nm v=12V` |
| current_curve | A | each torque; v curve 5% | current over the torque, in the same way |
| angle | deg | | how far it turns; for ever is `360` |
| resolution | deg, x | | steps of a turn are `x` |
| play | deg | | |
| gear_ratio | x | | |
| pulse | s | | PWM: both ends |
| plug | text | | order number or name of its plug |
| mass | g | | |
| length | mm | | the three sides of its case, the longest first |
| width | mm | | |
| depth | mm | | |
