# Findings that are still open

68 of the 237 that ten guests, sessions with a model of another maker, had reported by 25 December 2026, 12:20 UTC, in our own words and looked at by us. They serve as
a reference, and nothing that a guest wrote is merged. 165 are repaired, 4 were wrong. The lines without a number are our own, of the last day. Take a line out in the
commit that settles it.

In each part the dearest wrong answer comes first. "Run": seen with the program of the tenth train. "Read": seen in our code, or in the maker's document. "Not checked": we have not read that document.
Where no place is named it is the `package.nhl` of the part. Line numbers are those of 25 December and may have moved.
Somebody has these already, so they are only named: 01-24, 02-7, 05-15, 05-17, 05-19, 05-22, 06-42, 06-43, 06-48, 06-49, 10-15, 10-19 and parts of 05-24, 09-36, 10-14, 10-16 (first-train.md).

## boards
- 07-12: a board read from factory files whose paste file for one side is there but empty comes back with solder paste on the bare pads of that side: an empty file is taken for a missing one, crates/nihilo-decompile/src/lands.rs:179. Run. Harm only if it is ordered again from that source.
- `fab --draft` writes into its report how long the whole `fab` would take on this computer (`no_coverage`), so two computers write different reports. Its place is a field of its own, as `host_seconds`. Run on GitHub, 25 December.
- 07-9: where a strong net goes down through a field of vias, webs of ground of 0.10 mm stay between them, and `fab` refuses its own board (F014): BSC014N06NS with tracks of 0.15 mm. `barriers` in crates/nihilo-fab/src/layout/pour.rs:197. Run. Nothing wrong is ordered.
- 07-10: `decompile` makes round apertures up to 0.002 mm too large, so pads 0.15 mm apart come back 0.148 mm apart and `check` refuses them (C037). crates/nihilo-decompile/src/gerber/macros.rs:209. Run.
- 07-11: a bare spot for the jig may stand nearer to the edge of the board than the square of 2.4 mm of a `TestPoint` may, so `check` refuses the board that `decompile` reads back. `copper_fits` in crates/nihilo-fab/src/layout/spots.rs against `clash_with_board` in crates/nihilo-geom/src/place.rs. Read. Beside parts it is repaired on the router's branch since 12:16 (5ebeb87f5).
- `order.md` says "it costs extra" for every hole below 0.3 mm (crates/nihilo-fab/src/sheet.rs:254); note 3 of the factory's page asks for more only at 0.1 and 0.15 mm, and at 0.2 and 0.25 mm if the pad is below 0.45 mm. A via of 0.45/0.2 mm is named wrongly. Four layers are judged by the rules for two.
- Copper of 70 um is not priced, and nothing says so.
- `fab` tells of heat last, after everything else has run, and a `fab` that is done with files and attacks has no exit code until the test of finished boards is worked out, 12 minutes for one device: say earlier that the files stand.
- The test of finished boards passes a `examples/room-climate` without its sensor of temperature and humidity, the part the device is for: the driver of the sensor knows that nobody answers, the jig's program never asks it. `fab` says so among what it does not find.
- What the program answers to a mistyped word leads astray in seven of 55 tries: `explain languge` names parts and not the topic `language`; `parts "transistr volts>=60V"` says that the registry has nothing like that, with exit code 0, instead of naming `transistor`; `sim --scenario boot` offers `--version` instead of `nihilo sim boot`; `add sht4` finds nothing where `explain sht4` finds the SHT40; `explain C999` offers `Cap` and `Coil` instead of saying that there is no such code; `build` gets no hint; `-C nowhere check` says T001 without a next step.
- 07-8: `decompile` writes names with a slash without quotes, so the source it makes cannot be read (crates/nihilo-decompile/src/source/chains.rs:48).
- crates/nihilo-geom/src/classes.rs:114 calls the permittivity of the solder mask a usual value; the factory's own list has 3.8, and 0.6 mil on copper, 1.2 mil beside it, where we take 0.02 mm.

- `examples/joint24`: P011, GND and `let_in.GATE`, up to 42 V apart, lie 0.20 mm from each other where 0.3 mm are advised, and four more like it; F029, the copper of VIN gets 24 K warmer than the board at 10 A, and eight more places. Both are only notes in the report.

## simulation
- 05-25: the voltage limits of `passive` pins are judged in no run: 24 V at the gate pin of an FS8205A for 10 V, 24 V at CELL of a MAX17048 for 12 V, all green. crates/nihilo-native/src/session/report.rs:217. Run. A transistor with `gate` in its rating is judged.
- 05-24: a pin that bears less than -1 V gets no clamp in the circuit and still counts as protected, so its lower limit is never looked at: -24 V at an input of the INA240 for -6 V, green. crates/nihilo-native/src/circuit/plan.rs:1477, judge.rs:116. Run. The red team's half waits for the first train.
- 05-26: of a part with several elements only the first is judged for volts and amps: 48 V at the second transistor of an AO4606 for 30 V, green. plan.rs:439. Run. LIMITS.md says so.
- 05-28: `max` of a supply output, a supply input, an analog or a ground pin is compared with nothing: 33 mA out of V3 of a CH343P for 10 mA, green. plan.rs:1420, judge.rs:117. Run.
- 02-3: `redteam first` takes minutes where a scenario does, because `late` in crates/nihilo-lab/src/redteam/lists.rs:104 waits for the end of the longest one. Read. Costs time only.
- The volts of a net are never held against what the source says of it: 4.33 V on `net V3V3 3.3V` pass `check` and `sim`.
- In ten step-down converters whose diode is a part of its own the fast simulation gives the diode next to no heat and the chip not all of it: both together 21 to 47 % less than `--exact` at full load, 37 to 69 % less in a short circuit (TPS54331 at full load 0.53 W for 0.91 W). Run. Mean supply currents of the IP2326 and IP5306 differ much at small currents (-35 for -12 mA, 8.9 for 2.3 mA). Of 104 test devices none changed its verdict.
- A scenario sets a quantity and an attack sets it again: whose word counts is not decided. `examples/blind/busbar-thermometer`: without the resistor at the end of its bus and with a neighbour that shorts it, both at once, no number arrives.
- For 24 V the red team advises `diode/smbj`, a clamp for both directions, because `clamps` (crates/nihilo-lab/src/redteam/mod.rs:950) takes the strongest and reads only the first diode of a model. On a supply that never comes the wrong way round one for one direction is better: a negative spark ends at -1 V, not at -29 V. The package holds a clamp for 14 V as well, and the advice does not say which of the two is meant.
- A capacitor is judged by the mean of the size of its current, over a second at least, whatever its frequency: `supply source with ripple of 10kHz` drives some 3.9 A through each input capacitor of `examples/joint24` (by hand from the voltage of the run), and the attack counts as harmless. The datasheet allows 3.5 A from 100 kHz on and 2.6 A at 10 kHz.
- `fab` breaks every part of a device once. For `examples/brain` these are 638 circuits, of which four were done after 50 minutes: its `fab` cannot end.
- At a corner where a device may be dead (-40 C) `never` counts as broken, but `by` is excused.
- `--test chain`, `from_nothing`, was red once on 25 December and green three times after it: cause unknown.

## chips
- On Windows no device with an Arm chip can be simulated: `rt/nh_thumb.h` calls `fmaf()`, which `rt/windows/math.h` does not declare. Seen in the results of run 51804645728, where `sim` of `examples/joint24` and `examples/arm6` ends with S010; the group was green all the same, for only the comparison of the systems looks at what came out. Number 11 of [first-train.md](first-train.md).
All of these refuse programs of others that are right; none makes a false green. Read in our code; what the makers' manuals say is the guest's reading, and nobody of ours has run those programs.
- 08-23, 08-24, 08-25: programs of ESP-IDF and esp-hal stop at their start on the ESP32-C3: eFuses beyond the calibration (registry/mcu/esp32c3/soc/adc.c:62), force bits taken out of two power registers (time.c:539), `rom_i2c_*` in the ROM (core.c:169).
- 08-30: registers of the NVIC for interrupts that a chip does not have give a fault, where Arm lets them read as 0: Klipper clears them all at its start, on every Arm chip. crates/nihilo-native/rt/nh_cortex.c:1073 and 1100.
- 08-32: a pad of an STM32 that is switched to its alternate function before the number is written has 0.1 ms, but none where function 0 is not modelled (PA8): `LL_GPIO_Init` of ST ends in a fault. registry/mcu/stm32/soc/pins.c:273, stm32f4/soc/pins.c:182.
- 08-29: the RP2354A refuses INT_EP_CTRL, which only a host needs, also as a device: the USB of Embassy. registry/mcu/rp2350/soc/usb.c:564.
- 08-27, 08-28, 08-31: STM32G0 and G4 refuse WUS without UESM, EGE without SE and APC without a pull, where they do nothing: Embassy, Klipper. registry/mcu/stm32/soc/usart.c:71, dma.c:259, power.c:324.
- `examples/brain` fails 6 of 349 attacks since its stop has a buffer. 24 V at either contact of `halt` lift `ears.A` to 9.0 V of 6.5 V (four attacks); 24 V plugged in under voltage send 16 mA through the protection of `imu.CS` and other pins on V3V3, of 5 mA that the program allows where a datasheet says nothing. First find out whether the board or a model is at fault. The sixth, `stimulus mistake.touching at 1`, is one of the harness: the contact has 24 V when no scenario says otherwise, and stands for a pin with 3.3 V. 30 more, all `stimulus`, no scenario judges.
- Four kinds of mistakes that no command finds: two rates on one serial line when a scenario looks only at its beginning; a sensor without supply that is fed through a pull-up to a rail that stays on; a counter of milliseconds that runs over after weeks; a temperature below zero read as a number without sign.
- The USB firmware of the STM32G4 reports ST's vendor number 0483: nobody may sell a product with it.

## parts
- `check` does not add up what holds a line high where one pulls it low through a resistor: with fourteen servos on the line of `examples/arm-driver` it ends with 0, and in `sim` nobody hears a word (see robots,
  the first). All the numbers are there: `drive`, `pull` and `vil` of the pins, the resistors between them. P004 judges the levels that a run has
  seen, but only `fab` asks it, and nobody runs `fab` on this device. Run; P004 read.
- 05-27: B5819W and MMBT3906 let go in their model at the very 40 V of their rating, so S003 never says that they get too much: 90 V over 100 kohm, green. Run. `diode/schottky` takes 1.2 times the rating and says why.
- 09-36, 10-4, 10-17: limits that count from another pin are missing: TPS55288 (nine pins against VCC, ISP and ISN against VOUT), BQ76930 and BQ76940 (TS2, CAP2, VC5B against VC5X, and the same at VC10X), BQ25895 (BTST 7 V over SW). Read in TI's documents: right.
- 10-14, 10-16, 10-23, 10-33: the same at the TPS26600 (five pins against RTN, to which its pad belongs, too), LM74700 (CATHODE 75 V over ANODE), LM74502 (SRC not above VS), BQ76952 (CP1, BREG). Read in TI's documents: right.
- 10-35, 10-11, 10-25, 10-34: the same at the TSC2046 (IOVDD above VCC), DAC8552 (VREF above VDD), INA228 and INA237 (40 V between the inputs), and between CANH and CANL of the TJA1042 (27 V), TCAN1044V (45 V), TCAN1042V and TCAN3414 (58 V). Read: right.
- 10-28, 10-32, 10-24, 10-27, 09-35: no limit at all at the outputs and the pump of the DRV8313 (read: right), at the outputs of the BTN8982TA and TMC2209 and at the bus of the MMC5603 (not checked); none below ground at SCL and SDA of the MLX90614 (-0.4 V, read: right).
- 09-33: BOOT and BST of ten step-down converters, and VCAP and GATE of the LM74502 and LM74700, are limited against ground only, not against SW or the supply. Read: right. ESTIMATES.md says so of the converters.
- 09-32: the enable thresholds of 14 regulators are typical ones, and `check` and the proof of a stop take them for guaranteed. Read. ESTIMATES.md says so, and how far off they are.
- 10-29, 10-30, 10-33: numbers better than the maker's: UCC27211A 46.2 and 9.1 °C/W and low below 1.2 V (we have 37.7, 3.6, 1.3); DRV8323RS -0.3 V at SW (our -2 V is for 30 ns); DRV8316C nSLEEP 1.6 V, VREF from 2.8 V; BQ76952 levels at the typical REG18. Read: right.
- 09-39: neither driver nor model of the SX126x knows the two corrections of section 15 of Semtech's document (500 kHz, clamp of the power amplifier): tests are green, a real transmitter may be weaker than they promise. registry/model/sx126x. Not checked.
- 09-35: the driver of the MLX90614 writes the emissivity into one cell; the gradient types (xCx) are said to need a second, 0x0F. The data sheet calls that cell reserved, and Melexis' page refused us the note that explains it: not checked.
- 01-26: two sources that fight on one net are not seen by `check` (no C016) if one is the regulator inside a chip that feeds its own logic, as 5VOUT of a TMC2209 beside an L78M05. crates/nihilo-check/src/power.rs:230, `bridged`. Run: `check` is silent, `sim` says S003 (836 °C).
- 09-37: the driver of the RV-3028 writes the EEPROM while the switch to the backup supply is on, which the manual forbids, if that was set before and only the clock output changes, and says OK. registry/clock/rv3028/rv3028_drv.c:66. Run: S002 at the second `rv3028_configure`.
- 06-21: `gear/reducer` begins with its input at 0 whatever `pose` says of the joint behind it, so a scenario away from 0 begins with a torque that no gear bears. registry/gear/reducer/reducer.c:25. Run: 10 degrees give 52 Nm at once, S002. The robots meet it first.
- 10-7, 10-10, 10-12, 10-14, 10-23, 10-33: highest currents are missing: BQ79616 (240 mA at CB, 5 mA at RX), BQ77915 (0.5 mA at LD), TPS26600 (10 mA), LM5146 (1 and 2 mA), BQ76952 (100 mA at VC, 2 mA at FUSE), TPS25940 (DVDT). Read: right; most are of use only after 05-28. TI names no limit for HO of the LM5146.
- 10-8, 10-22, 10-27: the DRV8302 does not ask for the pull-ups that TI requires at nFAULT and nOCTW, its sister does; W5500 (132 mA) and ADS1220 (0.5 mA) do not say what they draw. Read: right.
- 03-6: flags that only pull down still have input levels, 53 pins in 30 packages, so a right pull-up to 1.8 V is refused with C009 (CH221K). Run. A few of them are real inputs, as LIN.
- 10-20: ground at pin 2 of the BMI088, where Bosch wants it, is refused with C001. Run.
- 02-6: a DRV8876 that is awake with a capacitor at VREF wakes every 10 us: 3.4 s of a device take 90 s. Run. Costs time only.
- 09-27: no `lifecycle` at TJA1021, TJA1042, TJA1051, LSM6DS3TR-C, TB6612FNG and BH1750, which are said to be no longer recommended. Not checked; for the last two our own session found nothing of the kind on the maker's page.
- 01-27, 09-38: small: the help of C002 names `mcu.i2c(bus)` for every port (crates/nihilo-check/src/power.rs:50); the IP2326 asks twice for one capacitor. Read.
- XL1509 and DRV8301 change their frequency by themselves, without `converter_paces` that the other converters share, and when a short circuit ends their coil gets more than the chip lets through: 4.87 A for 4 A, 3.61 A for 2.7 A (`sim --exact`, eight phases). With the shared function a draft gave 4.17 A and 2.58 A. SY8089: 3.81 A for 3.5 A, cause unknown; DRV8323 is written the same way and was not swept. LM5164, TPS62130 and TPS61023 stay below their limits.
- `init --from battery` makes a device that its own red team breaks: 9 V and 12 V in the place of its cell reach the AP2112K, which bears 6.5 V, two of 312 attacks; six more nobody could judge. So `fab` makes no package of what a newcomer begins with. Run. `wifi` bears all of its attacks but two that nobody could judge. No test asks the templates for more than `check` and `sim`.
- By TI's newest sheets the TPS62130 has 45 and 4.5 C/W (the package 29.1 and 3.5, a third too cool in `sim`), the LMR14050 43.2 and 7.8 (42.5 and 3.8), the pad under the TPS26600 is 3.3 x 3.3 mm (2.66 x 2.46), and EN of the LM74700 is guaranteed at 2.6 and 0.5 V (typical 2 and 0.9 V). LMR16030: not read.
- The NP2-BS542 is rated 5.5 A though its comment says 2.7 A at 24 V.
- `walk` in crates/nihilo-lang/build.rs embeds what tests leave below `registry/`: build from a clean `registry`.

## robots
- `examples/walker` with 12 or 14 joints: no servo hears the board since the evening of 24 December, when its line got two resistors of 270 ohm. Against the pull-ups of fourteen servos (45 kohm each, an
  estimate) low is 0.55 V, and a servo takes up to 0.45 V. Run: 2,100 answers of 2,100 missing; `walk.py` says `fell: null`, 0.00 m and ends with 0, and the board has nothing to complain of. The test looks at
  ten joints only, which have 20 mV left. With twice 100 ohm both walk, 0.43 and 0.40 m in 8 s. More than eight servos need a line for each leg, or a driver that bears 12 V without the resistors.
- 06-42, 06-43, 06-48, 06-49 wait for number 6 of the first train: until the new `joint-group` is in, an arm that has stopped goes on pressing on whoever is in its way, or swings back when the push ends.
- 06-8: a right machine with one channel of `block/stop-two-channels` is refused with J020. Run. STATUS.md says so.
- A right machine is refused with J020: a contact that opens lets a line rise, an inverter takes the gate away. [NEXT.md, 4; `stop/cases/right-line-that-rises`]
- Of 2,384 places in random circuits that are cut, 73 are refused as alive, 29 of them for a part of zero ohms at a pin (`stop/left.md`). None of 10,548 that are alive is missed.
- `examples/joint24`: its package `bulk` says 135 °C and a sheet of 1 April 2022, the document that it links is one of 7 September 2018 and says 125 °C. The comment beside `cb1` says that a ripple of 2.4 V at 10 kHz drives 7 A through all three; by hand from a run it is 11.6 A. No scenario judges three attacks on `enc.angle`.
- `examples/joint24`: its test of finished boards finds 56 % of 888 mistakes, and 76 % of the 650 that a meter can see. 13 of its 14 scenarios end for the jig in their first lines, for the stimuli of the slide switch
  and of the plug have no `hand` (docs/FAB.md, "Production test"); with it the operator would do them, as with `switch/dip`. So no step moves the motor or opens the stop. A board without `dstop`, `cstop`,
  `ropen`, `dwatch`, `cwatch` or `rlost` passes, one without `hold` too, and one whose CPL, CPH, VCP, VM or GHA of the DRV8323 is not soldered. A test point at each of `drv.VDS`, CPH, CPL, DVDD, ENABLE and
  `LET` finds 9 to 14 more (Q014). R014: with the plug open the device says `alone`, and no promise says whether it should.
- `examples/joint24`: which broken part takes the stop away was tried with `nihilo faults` for the parts on the two ways of the stop alone, before two diodes were added to them. The gate driver, the chip, the
  transceiver, the encoder and the transistors are still to be broken, and the two ways once more.
- A capacitor between gate and source of a P channel, and an output that holds EN of an LMR16030, are not understood by the search behind a stop.
- examples/brain/README.md: its "22 %" is to be measured again.
