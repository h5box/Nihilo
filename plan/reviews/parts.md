# Second audit of new packages, 24 December 2026

Draw: `audit2/scripts/draw.py`, seed 20261225, 24 packages. Trees: motion ffcc048, power 6c52ddd, io ffb8f67,
signal eb14d42, arm 8b9af5d, joint beabe98. Program: `bin/nihilo-main2`; it has no `nihilo test` and does not
read `limits.csv`, so "the second reader's tables" below were compared by eye or by script, not by `cargo test`.
The turn of the parts in the assembler's drawing (`cpl`) was NOT verified for any part: the only drawings are
those that programs may not fetch.

## 1. `motor-driver/stepper` Drv8825 (DRV8825PWPR, C81582), parts-motion - RIGHT

Read: TI SLVSA73F, July 2014. Pins (p. 3), thermal pad, land pattern (row distance, width of the opening), VM, VREF, ISEN,
logic levels, 31.6 K/W, 2 kV, price and type name agree. Tried: V3P3OUT 3.3 V, DECAY open 1.257 V (mixed), VREF/5,
71 % at home, row 37 of table 2 (-20 % / 98 %), nHOME, 1.7 ms after the sleep, 3 A trip: all as in the document.

- `wrong behaviour` package.nhl:136: pin 15 V3P3OUT needs 0.47 uF (p. 3); without the capacitor neither `check` nor `sim` says a
  word, although the comment knows it. 1 uF is in the catalog: `need decoupling V3P3OUT 1uF`. A board without it has an
  unstable regulator behind VREF and the logic. The same for VCP: with the 1 Mohm alone (no 0.1 uF, p. 3) C001 is content.
- `untidy` package.nhl:178, test/limits.csv:61: the 2.5 A of the outputs stand only in a comment; nothing warns at 2.9 A below the trip
  other than the junction temperature.
- Mutations: gain 5 -> 8: noticed (12 expectations). V3P3OUT 3.3 -> 5 V: NOT noticed by the scenarios. Pins 7 and 8 exchanged:
  only `pins.csv` notices.

## 2. `battery/bq76940` Bq76940 (BQ7694003DBTR, C368606), parts-power - RIGHT, two silent omissions

Read: TI SLUSBK2I, March 2022, all of it but the packaging. 44 pins (p. 6, 7), DBT0044A land pattern (p. 62), absolute and recommended
limits (p. 8, 9), all registers with their reset values (p. 29-37), CRC over address, register and data (p. 26), thresholds of
OCD and SCD, delays, 250/400/800 ms, ship sequence, order number (3.3 V, CRC, 0x08, p. 3), price: agree. Played its four
scenarios with `nihilo-arm`; `nihilo-main2` cannot (S010, a model that includes a file of another package): it is older than the branch needs.

- `breaks a board` package.nhl:9-16: "The VC5X, VC10X, and BAT pins MUST have a diode from the top group input to the associated power
  pin" (9.1.3, p. 38, drawn in fig. 9-3, p. 43). The package does not mention the three diodes, the device in `test/` has none, no check
  asks for them. When the plug of the cells makes contact in an unlucky order, a cell input stands far above its supply. The
  same omission in `battery/bq76930` (diodes for VC5X and BAT, fig. 9-2).
- `wrong behaviour` package.nhl:44-52: CAP2 and CAP3 count as wired as soon as the NC pins hang on them; take the 1 uF away and `check` and
  `sim` stay silent ("a capacitor must be installed", table 9-1, p. 39). The filter capacitors at BAT and VC10X (Cf, 1 uF at least, p. 9) are
  asked for in a comment only.
- `wrong behaviour` SRP and SRN exchanged: no code of its own; only the sign of the current changes, and OCD and SCD never trip.
- Mutations: OV_TRIP after reset AC -> A0: NOT noticed (the driver writes it before anybody looks). VC2/VC3 exchanged: only `pins.csv`.

## 3. `logic/i2c-switch` Tca9548a (TCA9548APWR, C130026), parts-signal - pins and limits RIGHT, model wrong in two places

Read: TI SCPS207H, September 2024. 24 pins (p. 3), PW0024A (p. 37), limits (p. 4), 108.8 K/W, addresses, control register, reset, price: agree.
Own firmware: register 00 after reset, 0x71 does not answer, the last of several bytes counts, RESET, SDA/SCL of a branch exchanged is C014.

- `wrong behaviour` tca9548a.c:32 (`connect`), package.nhl:7: a branch WITHOUT its pull-ups is green. Take `rad` and `rac` out of the
  package's own test: `check` is silent, all three expectations hold. The model lifts the branch through a closed switch up to its threshold and
  lets it float there; the chip passes 1.9 V at 3.3 V (1.6 V at worst, Vo(sw), p. 6), the memory needs 2.31 V. "Connect to VDPUn through a pull-up
  resistor" (p. 3). The board does not work and nobody has said so. A port of the kind `b0`..`b7` needs the same rule as the bus of the controller.
- `wrong behaviour` tca9548a.c:32-40: two branches open at once, one at 3.3 V and one at 5 V (write 0x81 instead of 0x01/0x80): from then
  on every transfer fails in the simulation (HAL -1). The ideal switches close when SCL falls below 0.99 V and tip the charge of the branches into it: SCL
  goes 0.99 -> 2.31 V -> 0.99 V several times on each edge, false clocks. The document allows any combination (p. 1, p. 17). A good device looks broken.
- Mutations: channel shifted by one: noticed. Pins 4 and 5 exchanged: only `pins.csv` notices.

## 4. `switch/ec11e` Knob (Alps Alpine EC11E18244A5, C255515), parts-io - RIGHT, two omissions

Read: the maker's product page of exactly this type and catalogue ec_01 (update 2510), drawing no. 3 ("viewed from mounting side"). A C B at y -7.5, D E at +7,
lugs at x +-5.5 (12.5 over the outsides), holes 1.0, not mirrored; 36 detents, 18 pulses, chatter 3 ms, 10 mA 5 V, wave (A leads clockwise, detent on the edge of B),
type name, order number and price: agree. Turned right and left, pressed: counts right. A and B exchanged: counts backwards, seen at once in the simulation.

- `wrong behaviour` encoder_drv.c:6 (`encoder_init`) and encoder_drv.h: the maker demands at least 1 mA through A and B (product page, "Max./min. operating current
  10mA/1mA") and 0.5 mA at 5 V through the button. The driver uses the pull-up of the processor: about 0.07 mA at 3.3 V. Contacts that carry too little go unreliable with the
  years; neither the package, nor its comment, nor a check names it. Remedy: say it, and use 3.3 kohm to 3.3 V in the package's circuit.
- `wrong number` package.nhl:28: `volts 5V` is no guard: 12 V behind 1.2 kohm on D-E (10 mA, 12 V) passes check and sim without a word.
- C to ground forgotten: `check` silent, the simulation hears nothing (no finding of its own). FRAME open: silent (harmless).
- Mutations with the pads of A and B exchanged, and with 100 mA / 50 V: all 8 expectations still hold. Only pins.csv and limits.csv (which this branch's tests do not read) know.

## 5. `passive/electrolytic` Bulk470u25 (KNSCHA FZ470UF25V90RV0113, C3445246), arm - numbers RIGHT, polarity and ripple unguarded

Read: KNSCHA's specification for this very number (2022-03-17, 15 pages; copy of LCSC). 470 uF +-20 %, 25 V, 0.09 ohm at 100 kHz, -55..105 C, 10 x 10.5, pads 4.0 x 2.5
with 4.0 between them (p. 11, seen as a picture), price: agree.

- `breaks a board` package.nhl:8-13: PLUS and MINUS exchanged is accepted without a word: net declared 5 V or 12 V, MINUS on it, PLUS on ground: `check` clean, `sim`
  green, the voltage rises as usual. The maker (p. 11): "Usage in the reverse polarity results into a short-circuit condition that may damage or even explode the capacitor", more than
  1 V backwards is not permissible. Needs a `behavior` with nh_fault, or a diode in the model, and a wrong/ case.
- `wrong number` package.nhl:14: the ripple current is missing: 670 mA at 100 kHz and 105 C, x 0.70 at 120 Hz (p. 4). For a bulk capacitor at a motor bridge it is the number
  that decides; `rating` has a word for it (`amps`). LCSC's page says "670mA@120Hz", that is wrong: take the maker's.
- Leakage 117.5 uA after 2 minutes (p. 4) is not in the model: three of them take a third of a milliampere from a battery at rest. `untidy`.
- Over-voltage is told: net of 30 V is C023, 28 V in the simulation S003.
- The test is one expectation (63 % after 0.47 s). Mutations 25 V -> 250 V, 90 mohm -> 9 ohm, pads 1 and 2 exchanged (= polarity on the board!): none noticed, and there is no
  pins.csv and no limits.csv beside it.

## 6. `encoder/magnetic` Kth7812 (Conntek KTH7812-X-N-QN16, C20623408), parts-motion - RIGHT

Read: Conntek's datasheet (29 pages, no date; copy of LCSC). Pins (p. 3), top view and outline (p. 23): counter-clockwise from the upper left, not mirrored; EP 1.65; supply, field, INL, 11.6 mA,
SPI mode 3 and its times, opcodes, registers with their bits (p. 8), tables 12 and 13, order number, price: agree. No land pattern in the document; the package says so.
Own firmware, bit by bit: registers after start 00 00 02 02 c0 ff e0 00 00 80 (= table 6); 90 degrees clockwise 0x3fff/0x4000; Z := 0xc000 makes 0 of it, as in the example of p. 20; before
20 ms the old value comes; A high during the first millisecond.

- `wrong behaviour` package.nhl, pin 10: TEST "must be connected to ground" (p. 3, p. 4), but TEST on VDD passes check and sim. `required` asks only that it be wired somewhere. The same
  holds for every pin "to ground" that is written `required` (TEST of the MT6835, Test of the AS5047P).
- `untidy`: 4.0 V supply passes; the document has two ranges, 3.0-3.6 V and 4.5-5.5 V (p. 9, p. 10). The circuit of p. 3 has 10 uF beside the 100 nF; the package asks for 100 nF only.
- 7 V: C003. MISO/MOSI exchanged: C007, C011. GND open, NC wired: C001.
- Mutations: reset values of registers 2 and 3 changed: 47 of 47 hold. Pads of A and Z exchanged: 47 hold, pins.csv knows.

## 7. `battery/mcp73831` Mcp73831 (MCP73831T-2ACI/OT, C424093), parts-power - RIGHT, three silent mistakes

Read: Microchip DS20001984H (2020). Pins (p. 1), limits (p. 3-5), 4.20 V, 10 % below 66.5 %, end at 7.5 %, again at 96.5 %, 1000 V / RPROG, figure 4-2, table 5-1 (STAT low / high / open),
order number, price: agree. Own device: 2.65 V: 50.5 mA; 4.183 V under load; STAT 0.05 V while charging, 4.95 V when full; STAT at a 3.3 V processor is C010; 9 V is C004.

- `breaks a board` package.nhl:20-22: a cell the wrong way round (-4.15 V at VBAT) gets no finding: only the current is wrong. "All Inputs and Outputs w.r.t. VSS -0.3 to (VDD+0.3)V"
  (p. 3); the package gives VBAT, STAT and PROG no `absolute` at all, limits.csv says so in a comment ("the package has no word for") but the lower end, -0.3 V, has a word. A LiPo
  plug the wrong way round is an accident to expect, its polarity is not standardised.
- `wrong behaviour` model/charger/charger.h: PROG straight on ground ends in S021 "the simulation died: nh_tune() with a value that is not a number" instead of saying that nothing limits the
  current any more (the document allows 2 to 67 kohm, p. 4). RPROG 1 kohm (1 A, twice the maximum) passes check and sim: the thermal curve hides it.
- `untidy` package.nhl:41: "IPC-7351, nominal", pads 1.4 x 0.6 at +-1.15. The document has a land pattern of its own (p. 24): 1.10 x 0.60 at +-1.40, 1.70 between the rows; here only 0.90.
- Mutations: end of charge 7.5 % -> 20 % (that is another order code, AT): 19 of 19 hold. 7 V -> 70 V with 500 mA -> 5 A: 19 hold. Pads of STAT and PROG exchanged: 19 hold, pins.csv knows.

## 8. `analog/dac` Mcp4728 (MCP4728T-E/UN, C478093), parts-signal - RIGHT

Read: Microchip DS22187E. Pins (p. 2, p. 21), limits (p. 3), 202 K/W, 0x60 as the factory makes it, table 4-2, figures 5-7 to 5-15, order number, price: agree. The document has no land pattern (not verified).
Own firmware: the 24 bytes after power-on are c0 80 00 | c0 80 00 | d0 80 00 ... f0 80 00 (RDY, POR, channel, internal reference, code 0), four channels in one multi-write: 1.024 V, 1.024 V
(gain 2), 3.298 V (supply), 1 kohm to ground; 0x61 does not answer.

- `wrong behaviour` channel.h (`observe`): an output that has to SINK ends in S002 "an output is held above what it should give; that it pulls down is not computed": 5.1 kohm from an output to 3.3 V is enough.
  The chip sinks 25 mA (p. 3) and is rail to rail; every device whose DAC pulls something down (an op-amp input biased to the supply, a current sink) fails `sim`. It is said, not hidden, but it is
  a red run for a good board.
- 7 V on VDD is refused, though as C009 (the bus), not C004. LDAC open: C001. SDA/SCL: C014. 47 ohm at an output: S002 "gives all it can, 24 mA". Output on VDD: C024.
- Mutations: factory reference internal -> supply, gain command 110 -> 111, pads A and B exchanged: 18 of 18 scenarios hold; the first two belong to test/bench/Mcp4728.c, which does check them (read, not run: no cargo build here).

## 9. `connector/jst-ph` PhSide2 (JST S2B-PH-K-S(LF)(SN), C173752), parts-io - pins and footprint RIGHT, temperature doubtful, test proves nothing

Read: JST's sheet ePH.pdf of jst.com (upload 2025/06, 5 pages) and the older copy of LCSC. The new one shows the side entry type "viewed from the connector mounting surface": opening below, circuit no. 1 on the left, as here.
2.0 pitch, holes 0.7 +0.1 (here 0.8), front 6.25 before the posts, 5.9 x 7.6 x 4.8, 2 A, 100 V, order number, price: agree. (www.jst-mfg.com, the address in the package, refuses programs with 403; not tried again.)

- `wrong number` package.nhl:15 and test/limits.csv: `ambient -40C..105C`. Both editions that I could read say "-25 C to +85 C (including temperature rise in applying electrical current)" (p. 1), and so does
  LCSC. Whoever wrote it should name the edition; the row in limits.csv repeats the package, not the sheet. At 2 A the 85 C include the contact's own heat.
- `untidy`, but it is the second time: test/main.nhl says "The rated current on each pair of contacts" and does not send any current through the connector: the load hangs on net V1 as the supply does. With 6 A instead of
  2 A it passes; with the connector taken out of the device it passes too. The load has to hang at `j1.P1`/`j1.P2` from the outside, the supply on the board.
- No pins.csv: contacts 1 and 2 exchanged, 2 A -> 20 A and 100 V -> 1000 V: nothing notices. For a battery plug this is the polarity. A net of 120 V on it: `check` silent (`volts` of a connector is not compared).
- The package's own comment warns that LiPo cells come with either polarity: good. The simulation shows -3.7 V when the cable is reversed.

