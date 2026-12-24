# Second audit of new packages, 24 December 2026

Drawn by lot with a fixed seed, 24 packages. Trees: motion ffcc048, power 6c52ddd, io ffb8f67,
signal eb14d42, arm 8b9af5d, joint beabe98. Program: that of the main line at 667764e; it has no `nihilo test` and does not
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
scenarios with the program of the branch `arm`; that of the main line cannot (S010, a model that includes a file of another package): it is older than the branch needs.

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

## 10. `diode/b5819w` B5819w (JSCJ "B5819W SL", C8598), arm - RIGHT

Read: JSCJ's sheet (rev. D, March 2015; copy of LCSC). 40 V, 1 A, 9 A for 8.3 ms, 500 mW, 200 K/W, -55..125 C, cathode at the bar = pad 1, body, price: agree. Pads 0.9 x 0.95 at +-1.575; the maker's 0.8 x 1.0 at
+-1.62 (p. 3) cover the same copper. Model against the curve of p. 2: 0.315 V at 0.1 A, 0.53 V at 1 A warm (0.48 V cold), 0.24 V at 10 mA. The reverse current is 5 to 20 times too small (1.6 uA, the curve has 5 uA at 1 V to 33 uA at
40 V); the package says so.

- 3 A and 2 A: S003 three times (current, heat, chip temperature). 48 V across it forward: C020. Turned round: no finding of its own, the output is 0 V.
- `untidy`: no pins.csv and no limits.csv beside it, though this is the branch whose test reads them. 40 V -> 400 V with 1 A -> 10 A, breakdown 40 -> 400 V, and anode and cathode pads exchanged: all scenarios hold.

## 11. `imu/six-axis` Qmi8658a (QST "QMI8658A", C3021082), parts-motion - RIGHT in pins, pads and numbers; wrong with an open address pin

Read: QST 13-52-25 rev. A, 88 pages (copy of LCSC). 14 pins (table 3, p. 11; figure 7 is the top view, pin 1 top left), LGA 3.0 x 2.5 (fig. 38, p. 85: lands 0.475 x 0.25, 0.1 mm from the edge), 1.71..3.6 V, absolute 3.6 V,
-40..85 C, 2 kV, 400 kHz, price: all agree. The document draws no land pattern; the package says that its lands are the pads of the case.

Run (raw I2C, own firmware): who 05, revision 7c, CTRL1 20, register 4D 80, no auto-increment after power-on (05 05 05) and 05 7c 60 with it, 25 C = 0x1900, 1 g = 0x4000 at 2 g, 10 degrees/s = 0x5000 at 16 and 0x00a0 at 2048 degrees/s: all as printed.

- `wrong behaviour`: **SA0 left open: the model answers at 0x6B, the chip at 0x6A** (p. 9 "leave the SDO/SA0 float ... will set the I2C slave address to 0x6A", also p. 83). `sim` is green with 0x6B, the board is silent. CS left open is the reverse:
  the chip is in I2C mode by its 200 kohm (p. 11), the model never answers, although package.nhl says "Open or on VDDIO for I2C". Cause: qmi8658.c never calls `nh_pull` (bmi088.c:313 does); the `pull 200k` of package.nhl alone does nothing.
- `wrong behaviour`: RESV (pin 10) on ground is silent; p. 9: "should NOT be connected to GND or Logic Low". The package knows it as a comment only.
- `untidy`: "VDDIO should be driven no later than VDD" and a ramp of more than 40 V/s (3.3.2 and 3.3.3, p. 15/16) stand nowhere; the model starts with VDD alone.
- 5 V at VDD: C004. SDA and SCL exchanged: C014. CS on ground: no answer. VDDIO or RESV-NC forgotten: C001. Pull-ups and capacitors forgotten: the program adds them.
- Mutations: both scales are noticed (3 scenarios fail each). Revision 0x7C -> 0x68, and pads 1 and 4 exchanged: 25 of 25 hold.

- **The LIS2DW12 in the same directory has the same fault** (not drawn; found by looking for it, verified in its document, LCSC copy, table 3 and note 1: "SDO/SA0 and CS pins are internally pulled up"): SA0 open, my firmware reads 44 at 0x18, the chip would answer at 0x19. The model has the sentence
  "SA0 is high or open: it answers at 0x19 then" (lis2dw12.c:222, and qmi8658.c:230 has its twin): it cannot be said for "open", since nobody calls `nh_pull(p, PIN_SDO_SA0, NH_HIGH)`. One line in each `power()` repairs both, and another one for CS. 21 parts have a `pull` in the package and no `nh_pull` in the model;
  the others pull down, as far as I could see, where the model's low is right. LSM6DSV16X (CS) and CH224A (CFG2, CFG3) are younger than my export: worth a look.

## 12. `battery/bq34z100` Bq34z100 (TI "BQ34Z100PWR-R2", C7220642), parts-power - RIGHT, one false sentence

Read: SLUSF37 (Dec 2022) and the technical reference manual SLUUCO5A. 14 pins (table 5-1), REGIN 2.7..4.5 V, absolute 5.5 V, 103.8 K/W, 1.5 kV, address 0x55, 66 us between STOP and START, price, order number: agree. All 43 defaults of
flash.csv that chapter 3 of the manual prints (41D9, 1000 mAh, 2800 mV, 0.4768 ...) are the same.

Run on one cell at 4.0 V with 10 mohm: REG25 2.501 V; no answer 100 ms after the start (250 ms, p. 5); device type 0x0100; pack configuration 41d9; 4000 mV, 0 mA, -1000 mA at 1 A of load, 298.1 K: as the documents say.

- `untidy`: package.nhl:70 "The maker's land pattern: 0.65 mm apart, rows 5.6 mm" with pads of 1.6 x 0.35. The maker's (PW0014A, p. 26) is 1.5 x 0.45, rows 5.8 mm. It can be soldered, but the sentence is false, and the lands are 0.1 mm narrower.
- `untidy`: `junction -65C..150C` is the storage temperature. The sheet has no junction limit; it functions from -40 to 100 C (p. 4).
- 5 V at REGIN: C003. Four cells at BAT: C004. CE forgotten: C001. SDA and SCL exchanged: C014. SRP and SRN exchanged: the current has the wrong sign, no finding. Cell the wrong way round: S003 for REGIN (-3.84 V, limit -300 mV) and for the protection of BAT and CE.
- Mutations (rows 7.6 mm; SRP and SRN exchanged; 41d9 -> 41c9; 1000 -> 2000 mAh; 45 V at REGIN): 5 of 5 hold every time. pins.csv sees the second.

## 13. `comms/can` Tcan1044v (TI "TCAN1044VDRQ1", C1852061), parts-signal - RIGHT

Read: ZHCSIP6B (English SLLSF17), October 2021, the document of exactly this order number. Pins (p. 3, D package), 4.5..5.5 V, VIO 1.7..5.5 V, 6 V and +-58 V, 128.1 K/W (p. 5, column D), 150 C, 3 kV, D0008A, price: agree. 70 ns and 65 ns are the
typical ones of p. 8, 2.6 ms and 20 us lie inside its limits, 4.2 V and 1.56 V are p. 5.

Run with two of them on 60 ohm: recessive 2.5 V; frames in both directions; in standby the partner hears nothing and the sender reports "alone"; STB left open means standby (pull-up, p. 8): as printed.

- No terminating resistors: "error" at the controller. TXD and RXD exchanged: C007. VCC at 3.3 V: C003. VIO open: C001. VIO at 5 V beside a 3.3 V controller: C009.
- `untidy`: CANH and CANL exchanged at one node: no finding of its own in check, only nothing arrives. Waking up over the bus, one of the reasons to buy this part (8.4.3.1), is missing in the model; only a comment in can.c says so, not package.nhl.
- Mutations: delay 70 ns -> 7 us, the driver 45 -> 4500 ohm, time-out 2.6 -> 26 ms, rows 5.4 -> 7.4 mm, 58 -> 580 V: 44 of 44 hold every time. For this part the test proves that a frame arrives, nothing else.

## 14. `sensor/ltr303` Ltr303 (Lite-On "LTR-303ALS-01", C364577), parts-io - RIGHT

Read: DS86-2013-0004 rev. A (copy of LCSC). Pins (p. 4; the outline of p. 2 is the top view, 1 bottom left, 6 top left), land pattern 0.30 x 0.65, 0.65 apart, rows 1.80 (p. 29), 2.4..3.6 V, 3.8 V, 20 mA, -30..70 C, 1 uF, price: agree.
Where the sheet contradicts itself (reset value of 0x85: 0x01 on p. 13, 0x03 on p. 15 and 25) the package takes the one that is said twice.

Run (raw I2C): 80 = 00, 85 = 03, 86/87 = a0 05, 8f = 08, limits ff ff 00 00, 9e = 00; at 200 lx, gain 96 and 50 ms 1503 and 4678 counts, inside the 1050..1950 and 3250..6100 of p. 6; status 7c, after reading 78; INT low above the limit.

- 5 V: C004 and three times C010. SDA and SCL exchanged: C014. NC wired: C001. INT without a pull-up: only that no level comes, no finding.
- Mutations: the test tells "dark", "lit" and "sun", so far apart that channel 0 with twice the counts passes. Reset values 03 -> 01 and 08 -> 00, pads 1 and 6 exchanged, 36 V and 38 V: 4 of 4 hold every time.

## 15. `gate-driver/drv8701` Drv8701e (TI "DRV8701ERGER", C90964), parts-motion - RIGHT, two capacitors nobody asks for

Read: SLVSCX5B (ti.com, and the copy of LCSC of 2018, which still has the land pattern RGE0024F). 24 pins and the pad below (p. 3, top view, E version: 14 EN, 15 PH), 5.9..45 V, 47 V, 5.75 V, gates 12 V over VM, SP/SN -0.5..1 V,
30 mA, 10 mA, 34.8 K/W, 2 kV, pads 0.24 x 0.6 at 1.9, 2.8 x 2.8 with 4 x 1.23 of paste, price: all agree.

Run with four IRLML0060 and 50 mohm at 24 V: DVDD 3.32 V, AVDD 4.82 V, VCP = VM + 9.5 V, awake after 1 ms, chops at 2.05 A for VREF 2.05 V, SO 50 mV at rest, gates 9.31 V, nFAULT high: as in 6.5. With 1 A it chops at 1.44 A: that is
the blanking time of 2 us with 500 uH, and right.

- `wrong behaviour`: **the capacitor at VCP (1 uF to VM) and the one between CPH and CPL (100 nF) can be missing: check and sim are green, VCP stays at 32.8 V.** p. 4 lists both as external components, 7.3.10 "requires" them. `required` is content with a test
  point on each pin. On a board without them the high side never turns on, or nFAULT blinks. A capacitor from VCP to ground instead of VM passes, too. The DRV8825 has the same gap (section 1).
- VCP on VM: nFAULT goes low, as it should. GH1 and GL1 exchanged: S003 (16.5 A in the transistor). SP and SN exchanged: no current, nFAULT. nSLEEP open: C001.
- Mutations: off-time 25 -> 30 us and offset 50 -> 0 mV are noticed. Trip level 1 -> 2 V, pads GH1 and SH1 exchanged, 70 V instead of 47 V: 34 of 34 hold.

## 16. `monitor/ina219` Ina219 (TI "INA219AIDCNR", C87469), parts-power - RIGHT, one limit left out although the language has a word for it

Read: SBOS448G of December 2015 (ti.com, PDF of 2026). SOT-23 numbering of p. 3 (not that of the SOIC, which is the other way round), 3..5.5 V, 6 V, inputs -0.3..26 V, SDA 6 V, 3 mA at 0.4 V, 135.4 K/W, 4 kV, pads 1.1 x 0.45 on rows 2.6 mm
(drawing 4211034/C, p. 37), price: all agree.

Run with 24 V, 0.56 ohm and 100 mA, registers byte by byte: configuration 399F; shunt 15E5 (56.05 mV, 10 uV a step); bus BB0A (5985 x 4 mV, CNVR set); calibration 1000 gives current 15E5 and power 1A35, which are equations 4 and 5;
/1 stops at 0FA0; CNVR is cleared by the write of the mode and by the read of the power register; bit 0 of the calibration cannot be written (FFFE); too large a calibration sets OVF; reset gives 399F and 0000. 0.7 mA. All as in 8.5 and 8.6.

- `wrong behaviour` package.nhl:15: **SCL has no absolute limit.** Page 4 gives it VS + 0.3 V (SDA may have 6 V). My device with the chip at 3.3 V on a bus that is pulled up to 5 V by 4.7 kohm passes `check` and `sim` without a word; the simulation itself sees 3.95 V at SCL, 3.6 V are allowed. (Without resistors of one's own the program pulls the bus up to 3.3 V, and all is well.)
  test/limits.csv:5 knows the number and files it below "the package has no word for"; the word is `over-supply 0.3V` (LANGUAGE.md, "Packages"), and with it `check` says C010 at once (tried on the INA237, section 22). (Correction: this section said "clean" before.)
- Told: 30 V at the inputs S003, data and clock exchanged C014, A0 open C011, an input or VS open C001, A0 on VS S002 (declared: only address 0x40, so two of them on one bus cannot be described). IN+ and IN- exchanged: only the sign is wrong, no finding.
- `untidy`: p. 11 says that a hard short of the load can destroy the inputs by dV/dt where large currents are available, and that 10 ohm in series with each input protect them up to 26 V. Neither the package nor its test at 24 V has the resistors or a word of it.
- Mutations: range of the shunt / 10 is noticed. Reset value 399F -> 019F, power ten times too large, 260 V at the inputs, rows 3.6 mm, IN+ and IN- exchanged: 3 of 3 hold every time.

## 17. `memory/i2c-memory` M24c64 (ST "M24C64-RMN6TP", C79988), parts-signal - RIGHT, clean

Read: DS6638 Rev 38 of February 2023 (the package used Rev 33 of 2016: the numbers are the same). SO8N seen from above (p. 2), -0.5..6.5 V, 3 kV, SDA 0.4 V at 2.1 mA, write 5 ms, 3 uA and 2.5 mA, price: all agree. Pads 1.55 x 0.6 at 5.4 mm; ST's own (p. 40) are 1.4 x 0.6 at 5.3 mm.

Run byte by byte: new cells FF; four bytes from 001E land at 1E, 1F, 00, 01 (roll-over in the page, 5.1.2); no acknowledge while it writes, ready within 5 ms; reading goes from 1FFF on to 0000; A15..A13 do not count; an address without data starts no write;
WC high: data bytes not acknowledged, nothing changed; 0x58 (identification page) is silent, as in a type without D. All as in chapter 5.

- Told: 7 V, E0 or WC open C001, data and clock exchanged C014, two of them C012, E1 high S002 (declared: only 0x50).
- `untidy`: the order number is the **R** type, 1.8..5.5 V and 1 MHz (table 10). The package gives the limits of the W type, 2.5..5.5 V and 400 kHz, so a board with 1.8 V is refused (C003) although the part in the reel can do it. On the safe side, and said in m24c64.csv line 1.
- Mutations: page of 16, and data acknowledged with WC high, are noticed. Page of 64 (real chips would then lose data in every long write), write time 5 us, 65 V, rows 7.4 mm, SDA and SCL exchanged: 3 of 3 hold.

## 18. `sensor/hall` Drv5055a3 (TI "DRV5055A3QDBZR", C266128), parts-motion - RIGHT, one forbidden circuit passes

Read: SBAS640C of June 2026 (ti.com; the package used the first edition of January 2018). SOT-23 of p. 3: 1 VCC, 2 OUT, 3 GND; 3..3.63 V and 4.5..5.5 V; 7 V; 1 mA; 170 K/W; 2.5 kV; pads DBZ0003A (p. 30) 1.3 x 0.6 at 2.1 and 0.95; price: all agree.

Run: 1.648 V at rest, start after 175 us, 6 mA; the example of p. 11 (67 mT, 50 C, 3.3 V: 2685 mV) gives 2.682 V; at 3.6 V and -50 mT 0.981 V (ratiometric, 0.982 expected); it stops at the rails.

- `wrong behaviour`: **a capacitor of 100 nF straight at OUT passes check and sim without a word.** p. 15 (7.1.3): "Do not connect a capacitor directly to the device output without a resistor in between because doing so can make the output unstable." It is the first thing many people
  do with an analog sensor, and with this one it can make it oscillate. The comment of the package does not say it either.
- `untidy`: rev. C says 3 mA (5 V) and 2 mA (3.3 V) and a junction of -40..170 C; the package has 6 mA and 150 C from 2018, both on the safe side.
- Told: 7.5 V C004, 4 V S002 (between the ranges), GND open C001, VCC and GND exchanged C003 and C006. OUT and GND exchanged: no finding of a rule, only wrong volts (-1.6 V).
- Mutations: 16 instead of 15 mV/mT is noticed. Start 17 us instead of 175, delay 10 ns instead of 10 us, pads VCC and OUT exchanged, 70 V: 14 of 14 hold.

## 19. `battery/bq76930` Bq76930 (TI "BQ7693001DBTR", C2862721), parts-power - RIGHT, the same omissions as section 2

Read: SLUSBK2I as in section 2. The type 01 is the one with 2.5 V at REGOUT, CRC and 0x08 (p. 3), and that is what the package says; 30 pins of p. 5, sets of 36 V, cells n x 7.2 V, 86.5 K/W, price: all agree.

Run with ten cells of 3.7 V, frames byte by byte with their CRC: silent until TS1 is lifted; then status 00, ctrl 10 00, trips AC 97, gain 04 and E0 (380 uV), offset 1E; cell 1 reads 25BA = 3.700 V; BAT 5E51 = 37.0 V by the formula of p. 21; TS1 and TS2
0C45 = 1.200 V, the die at 25 C, because TEMP_SEL is 0 after reset; a byte with a wrong CRC is not acknowledged and not written; 01, 10 into SYS_CTRL1 ships it. REGOUT 2.515 V.

- `breaks a board`: the diodes from the top input of each set to VC5X and BAT ("MUST", 9.1.3, p. 38, fig. 9-2) are neither named nor asked for, and the device in `test/` has none. As in section 2.
- `wrong behaviour`: 1 uF at CAP1 or CAP2 left out, or the capacitor of BAT to ground instead of VC5X: silent. SRP and SRN exchanged: silent.
- Told: REGSRC on the whole pack S003 (37 V, limit 36 V), VC5X and BAT exchanged S003, TS2 or NC open C001.
- Mutations: 3.3 V instead of 2.5 V at REGOUT is noticed. VC2 and VC3 exchanged, BAT 720 V: 13 of 13 hold.

## 20. `logic/translator` Transceiver245 (Nexperia "74HC245D,653", C5625), parts-signal - RIGHT, clean

Read: 74HC_HCT245 rev. 6 of 6 September 2021 (the copy of LCSC; assets.nexperia.com refused, 403). 20 pins of p. 3 (B7 at 11 to B0 at 18), DIR high = A to B (table 3), 2..6 V, 7 V, 20 mA of clamping, thresholds at 2, 4.5 and 6 V (table 6), 25/9/7 ns, 80 uA, 2 kV, price: agree.
Pads 2 x 0.6 on rows 9.3 mm: the document has only the body SOT163-1 (leads 10.0..10.65 mm over all, Lp 0.4..1.1); the pads cover the leads on both sides. The maker's own land pattern was not to be had.

Run at 4.5 V: 4.339 V at 6 mA (typ. 4.32), 1.3 V is low and 3.2 V high, OE high lets both sides go, DIR low turns the way.

- Told: 8 V C004, 5 V into a chip at 3.3 V C004, OE open C001, both ends driven S003 (180 mA), VCC and GND exchanged C003 and C006, VCC open C006.
- `untidy`: A1 (an input while DIR is high) left open passes check and sim. The supply current of table 6 holds only for inputs at VCC or GND.
- Mutations: DIR the wrong way round is noticed. All delays ten times longer (test/bench would see it), B0 and B7 exchanged (`pins.csv` would), 70 V and 780 mA, rows of 5.4 instead of 9.3 mm (nobody would see it, and no chip could be soldered): 23 of 23 hold.

## 21. `sensor/magnetometer` Tmag5273a1 (TI "TMAG5273A1QDBVR", C3716049), parts-motion - RIGHT, clean

Read: SLYS045C of April 2026 (ti.com). 6 pins of p. 4, 1.7..3.6 V, 4 V, SDA, SCL and INT 7 V, 2 mA at 0.4 V, 162 K/W, 2 kV, 0x35 for the A types, pads 1.1 x 0.6 on rows 2.6 mm (p. 55), axes of figure 6-1 (north pole = positive; x to the left, y up, z into the board), price: all agree.

Run register by register: 00 to 1C after power-on as in table 8-1 (0C = 6A, 0D = 01, 0E/0F = 49 54, 18 = 10, 1C = 10); the trigger bit in the register number starts one conversion (count 1, flag 1: 21); 10, -20 and 30 mT give 2008, BFF0, 6018 at 820 counts and
1004, DFF8, 300C at 410; 25 C gives 4464 (17508); the angle of x and y 1289 = 296.56 degrees, magnitude 48; POR goes with a 1; the interrupt pulls INT low. What the model lacks (CRC, sleeping, thresholds, another address) ends in S002, as its first lines say.

- Told: 5 V C004, data and clock exchanged C014, TEST open C001, two of them C012.
- `wrong behaviour`, not of the package but of `nihilo check`: **TEST on 3.3 V is silent, and so is GND itself on 3.3 V.** See "The compiler" below.
- `untidy` package.nhl: the comment names drawing 4214840 (DBV0006A) for the pads; this document has a drawing of its own, DBV0006A-C02, 4231316/A, 1.4 mm high at most (package: 1.45). The numbers of the pads are the same.
- `untidy`: a supply that rises slower than 3 V/ms can upset the address in sleep mode (5.3, note 1). Stands nowhere.
- Mutations: 400/800 counts per mT, and the temperature the wrong way, are noticed. Address and status after reset, SDA and SCL exchanged, 40 V: 22 of 22 hold.

## 22. `monitor/ina237` Ina237 (TI "INA237AIDGSR", C2864837), parts-power - RIGHT, one limit left out although the language has a word for it

Read: SBOSA20A of May 2022 (ti.com, PDF of 2026). 10 pins of p. 3 (top view), 2.7..5.5 V, 6 V, inputs and VBUS -0.3..85 V, SDA and SCL 6 V, 177.6 K/W, 2 kV, pads 1.45 x 0.3 on rows 4.4 mm (DGS0010A, 4221984/A, p. 43), price: all agree.

Run with the numbers of the maker's own example (8.2.2: 97.2 mV, SHUNT_CAL 4050) at 24 V, registers byte by byte: after reset 0000 FB68 1000 0001 7FFF 8000 7FFF 0000 7FFF FFFF 5449 (tables 7-5 to 7-20); shunt 4BF2 = 19442 (97.2 mV and the 13 uV of the 1 Mohm at VBUS), current 4CCF = 19663
(19440 and 19660 in table 8-4), bus 1DDE (23.894 V), temperature 0C80 (25 C, 12 bits), power 23D83A = current x bus / 64; SHUNT_CAL 0 gives current and power 0; the range of 40.96 mV stops at 7FFF and sets MATHOF; one shot sets CNVRF and the read clears it; SOVL 18000 pulls ALERT low (flag 40).

- `wrong behaviour` package.nhl:16: **ALERT has no absolute limit.** Page 3 gives it VS + 0.3 V (unlike SDA and SCL). ALERT pulled up to 5 V with VS = 3.3 V passes `check` and `sim`. With `over-supply 0.3V` in the line, my copy says "C010: rirq puts 5V on d.ALERT, which survives 3.6V".
  test/limits.csv:4 knows the number and says that the package has no word for it.
- The same gap by the authors' own tables (all `limits.csv` compared with the packages by a script): INA219 SCL, INA226 SCL, INA228 ALERT, INA237 ALERT, MCP73831 STAT, VBAT, PROG, TP4056 PROG, DW01A OC, OD, VM, TPS3823 RESET, ME6211 CE and VOUT, XC6206 VOUT: 15 pins in 10 packages (12 in 9 since the MCP73831 was repaired in d7204e33). Verified in the document by me: INA219, INA237, MCP73831.
- Told: 7 V C004, data and clock exchanged C014, A0 open C011, A0 on VS S002 (declared: only 0x40), VS open C001. IN+ and IN- exchanged: the sign is wrong, no finding; VBUS open: 0 V, no finding.
- `untidy`: p. 32 has the same 10 ohm against dV/dt as the INA219, and nobody says so.
- Mutations: POWER twice too large, SHUNT_CAL and DIAG_ALRT after reset, 850 V, temperature with 10 bits, IN+ and IN- exchanged, rows 3.4 mm: **10 of 10 hold every time, nothing is noticed.**

## 23. `motor-driver/h-bridge` Drv8833 (TI "DRV8833PWPR", C50506), parts-motion - RIGHT, one circuit of the maker is refused, one capacitor nobody asks for

Read: SLVSAR1E of July 2015 (ti.com, PDF of 2026) and the copy SLVSAR1D that the package names (LCSC). 16 pins and the pad of p. 3 (HTSSOP column, not the WQFN one beside it), 2.7..10.8 V, 11.8 V, inputs 7 V, AISEN and BISEN -0.3..0.5 V, thresholds with those of nSLEEP apart, 500 k and 150 k,
200 and 160 mohm, 40.5 K/W, -40..85 C, 4 kV, price: all agree. Land pattern 4207609-3/U in the LCSC copy, seen as a picture: rows 5.6 mm, 1.6 x 0.3, opening 2.46 across and 2.31 along: agrees.

Run with 5 V and a winding of 10 ohm and 1 mH: the bridge comes on 1 ms after nSLEEP; 1 ohm at AISEN holds 0.185..0.188 A behind a peak of 200 mV (equation 1), nothing at AISEN 0.479 A (5 V / 10.37 ohm: 0.482); truth table 1 with 1/0, 1/1, 0/1; a short: nFAULT low, off, again and again; asleep 1.7 uA.

- `wrong behaviour` package.nhl:184 ff.: **the maker's own circuit is refused.** P. 11 (7.3.4): "To make the board design simple, the nSLEEP can be pulled up to the supply (VM)", with 20 to 75 kohm, since a Zener diode inside holds the pin at 6.5 V and bears 250 uA. 47 kohm from nSLEEP to VM = 10 V gives an error: "C010: rsl puts 10V on d.nSLEEP, which survives 7V".
  Nobody loses a board, but nobody can build this one either, and the message says that the resistor does not help. The DRV8701 (`max 250uA`?) and others of TI with the same Zener are worth a look.
- `wrong behaviour` package.nhl:196: the 10 nF from VCP to VM (p. 3, 10.1) is not in the package's `need decoupling` list as VM and VINT are. Forgotten, `check` only warns that a net ends (C002), and `sim` drives the motor at full voltage. From VCP to **ground** instead: silent. Same as the DRV8825 and the DRV8701.
- `wrong number` drv8833.c:1: "trips somewhere between 2 A and 3.3 A: the middle is an estimate". P. 6 has 2 A as the minimum and 3.3 A as the **typical** value. The model trips at 2.65 A, every other number in it is typical. A motor that starts with 3 A runs on most real boards and does not in `sim` (nor on the worst ones).
- `untidy`: the current document has another land pattern (PWP0016C, 4224559/B: rows 5.8 mm, 1.5 x 0.45). Both are the maker's.
- Told: 12 V C004, PAD open and AISEN open C001, a short through nFAULT, AIN1 and AIN2 exchanged only as the wrong direction. nSLEEP open: the bridge sleeps for ever, as the real one, `check` says nothing.
- Mutations: 100 mV at AISEN, AIN1 and AIN2 exchanged in the model, the time until it tries again x 10 are noticed. 20 mV at BISEN, a trip at 1.4 A, BOUT1 and BOUT2 exchanged, 118 V, rows 4.6 mm, a pad 1.46 x 1.31, 4.05 K/W: 35 of 35 hold.

## 24. `analog/load-cell` Cs1237 (Chipsea "CS1237-SOP8", C77801), parts-motion - RIGHT, one limit is written down and kept by nobody

Read: CS1237 user manual Rev 1.1 of 17 October 2014 (LCSC copy, the one the package names; 19 pages, Chinese). 8 pins of table 6, 6 V, digital pins VDD + 0.3 V (`over-supply` is used here), 1.57/2.34 mA and 1.26/2.11 mA, inputs 0.75 V from the rails at 64 and 128,
-40..85 C, 10 mA for the supply, price: all agree. The document draws only the case, the package says so and takes IPC-7351 for the narrow SO; the case fits.

Run with firmware of my own, every clock of SCLK by hand: first result 302 ms after power-on (t1 + t2), a bridge out of balance by 249.875 ppm gives 08301B = 536603 at 128 (536602 by table 8) and 001060 at gain 1; the 25th bit tells of a write and is cleared by a read, the 26th is 0, the 27th 1;
command 56 reads 0C after reset, 65 writes; 40 Hz: the first result after 75 ms; inputs shorted inside 000000; SCLK high for more than 100 us puts it to sleep, DOUT high, the register is kept, 77 ms until it is awake at 40 Hz. All as in 2.6.

- `wrong behaviour` package.nhl:79: **`max 10mA` at VDD does nothing.** P. 7 allows 10 mA of constant supply current; REFOUT is "the output that excites the sensor" (p. 9) and takes its current from VDD. A bridge of 330 ohm at REFOUT draws 17.0 mA in my simulation, one of 100 ohm 49.6 mA: `check` and `sim` are green.
  The usual load cell has 350 ohm. The limit is judged only for pins that drive a signal (nihilo-check/src/load.rs:309, nihilo-native/src/judge.rs:50); a `max` at a supply pin is neither refused nor used. The only package with one is this. The test beside it uses 1 kohm, which stays below.
- `untidy`: 3.9 V passes, though the document has 3..3.6 V and 4.5..5.5 V and nothing between. test/limits.csv says so, the package does not. Temperature: 10000 counts per kelvin are an estimate and named as one.
- Told: REFIN open C001, on ground S002, REFOUT open S002, SCLK and DOUT exchanged C011, 6.6 V C004 (its own test), an input on ground S002 (its own test). A 5 V processor at a converter with 3.3 V: the program adds a level shifter for SCLK by itself, and `sim` tells of the current when firmware drives DOUT (S003). AINP and AINN exchanged: only the sign.
- Mutations: the register after reset, 20 instead of 40 Hz, one period to settle, the reference twice too large are noticed. The flag of the 25th bit, AINP and AINN exchanged, 60 V, rows 3.95 mm, pitch 1.07 mm: 16 of 16 hold.

## The compiler: what no package can say or what nobody keeps

1. **A `ground` pin may lie on a supply.** `d.GND -- VCC` with the DRV5055A3 (its supply on the same net) and `d.GND -- V3V3` with the TMAG5273: `check` exits with 0 and says nothing, also with the newest program. nihilo-check/src/power.rs:61 asks only that the pin be wired. The same rule would catch every pin for the maker's tests that is described as `ground`.
2. `need` knows `decoupling`, `pull-up`, `pull-down` and `access` (nihilo-lang/src/partdef.rs:1017). A capacitor between two pins (VCP to VM, CPH to CPL, CP1 to CP2), a diode with its direction, a series resistor cannot be asked for. So the charge pumps of A4988, DRV8301, DRV8302, DRV8313, DRV8316C, DRV8317H, DRV8323, DRV8353S, DRV8701, DRV8825, DRV8833, DRV8876,
   TMC2208 and TMC2209 are only `required`: a test point or a capacitor to ground satisfies that, and the models give the full gate voltage without one. Verified in the documents by me: DRV8825, DRV8701, DRV8833. The same goes for CAP1 to CAP3 and the diodes of the BQ76930 and BQ76940.
3. `max` at a supply pin is accepted and judged by nobody (section 24). `rating { volts }` is judged for capacitors only, not for connectors and switches (sections 4 and 9).
4. Polarity: an electrolytic capacitor the wrong way round is silent (section 5).
5. No test compares pads. All 10 mutations of a row, a pitch or the size of a pad and all 23 exchanges of two pins went through the packages' scenarios; `pins.csv` would see exchanged names where there is one (not at the B5819W, the electrolytic capacitors and the JST PH), nothing would see the geometry; `limits.csv` is read by a test on `arm` and parts-base only. In all, 85 of 106 mutations were not noticed by the scenarios.

## What has been repaired since (heads of 13:42 UTC: parts-motion 67a1004f, parts-power c74fbf85, parts-io 7d3993ed, parts-signal 38c761e5), replayed with my own devices and the program of the branch `arm`

- Repaired, seen by myself: TCA9548A (a branch without pull-ups S002; both branches open: register reads 81), MCP4728 (an output can sink), MCP73831 (reversed cell S003 at -4.19 V, PROG on ground and 1 kohm S002, land pattern C04-2091-OT), KTH7812 (TEST on the supply S002; the gap between the two supply ranges is named),
  DRV8825 (470 nF at V3P3OUT is added by itself), BQ76930 and BQ76940 (the diodes are named in the package and stand in the test; "no check asks for them", says the comment, which is true).
- Not repaired: DRV8825 without the capacitor at VCP (silent); QMI8658A with SA0 open, CS open, RESV on ground; JST PH -40..105 C (in the package and in limits.csv); EC11E; the electrolytic capacitor; and everything of sections 10 to 24, which the authors have not had yet.

