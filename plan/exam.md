# What an exam of known mistakes found

Somebody who had not worked on Nihilo built 52 small devices with the chip and the parts of the first
version. Each has one mistake that an errata sheet, an application note or a repair report describes.
Beside them stand four correct devices and two variants of these. The program was that of 6e6ef5b.

- 43 of the 52 were caught: 41 rejected, 2 warned about. 9 were missed, 6 of them of weight.
- 26 of the 43 messages lead to the cause, 12 half of the way, 5 do not.
- `redteam` reported 17 errors on the correct devices. We judge 12 of them wrong.

The wrong ones on correct devices weigh more than the misses: who gets twelve false errors stops reading.

The devices themselves stay hidden, and a second set with motors, cables, gate drivers and machines
follows: the last word belongs to devices that nobody here has seen. Do not ask for them, and do not tune
to the descriptions below: repair the rule behind them. `repro/` holds two small devices that are not
part of the exam and show the first two errors.

## Wrong about correct devices

1. **Solver (`reader-sim`), before everything else.** `repro/regulator-above-its-input`: a cell of 3.8 V,
   a transistor against reversal, the regulator of the first version. `nihilo sim` says 8.15 V behind the
   regulator, for good; `nihilo sim --exact` says 3.3 V. Still so in 2044269. No node may rise above every
   source without an inductor: that is a law, and a test over random circuits can hold every run to it.
2. **Attacks (`nihilo-lab`), the cable.** `cut()` in `redteam/cable.rs` cuts a whole net. A load at one
   connector then stays with the source that was pulled out of another one, and feeds the device from
   behind: `repro/unplugged-supply-comes-back`. A wire belongs to a contact: what is pulled is what is
   plugged into that connector, and the loads at the others stay where they are.
3. **Attacks, what a device is blamed for.** Four cases in which it did right:
   - a level sensor is held at 0 % for the whole run, and the device fills the tank;
   - the cell is raised to 4.25 V, and the device reports 4.3 V instead of the 4.0 V of the scenario;
   - a press of the button fell into the time without supply, so a lamp is one setting behind;
   - a start button that is pressed for ever does not start a second time.
   A promise about a quantity that the attack itself changes, or that hangs on the very button the attack
   holds, cannot judge the device: harm, a dead firmware and a device that never comes back can. What
   remains is worth a note at most.
4. **Checks (`parts-base`), C025.** The current that a device may take from its supply is taken for the
   current of its small regulator, though the load hangs in front of it. Count what hangs behind it.

## Missed

| what | why it matters | whose |
|---|---|---|
| both CC contacts of a USB-C socket share one 5.1k resistor | no power from a cable with a chip in it, as with the first Raspberry Pi 4 | a rule: `parts-base`; a marked cable in `world/usb-host` and as an attack: `parts-io`, `nihilo-lab` |
| a second supply straight on the 5 V of the USB socket | feeds the computer from behind | the remark that `world/usb-host` makes already becomes an error: `parts-io`; two inlets on one net without anything between: `parts-base` |
| labels GND and 5V exchanged | whoever wires by the label destroys the device | the text against the net beside it, for ground, plus, minus and volts: `placer` |
| no watchdog in something that moves or heats | nobody is there to pull the plug | a note of `sim`: `runtime`, later |
| 66 uF at a USB inlet, 10 uF are allowed | the port of a computer may switch off | a rule: `parts-base` |
| only ceramic capacitors at the inlet | plugged in under voltage, cable and capacitor swing to twice the supply: harmless at 5 V, not from 12 V up | cables with inductance in the supplies of `world`: `parts-power`; plugging in under voltage as an attack: `nihilo-lab` |
| a large ceramic capacitor 1.2 mm from the edge | cracks when the board bends, and is a short circuit then | a rule: `placer` |

## Messages that lead nowhere or astray

- Firmware drives a pin that leads nowhere, or a wire of the harness ends at a contact without a net:
  only the broken promise is reported. Say it in the first line (`runtime`, later; `parts-base`).
- An input floats, for example a button without a pull-up: the chip reads noise, and nobody says so
  (`runtime`, later).
- A part whose supply is off lives on what comes through its data lines: say so (`runtime`, later).
- Two sides of a serial line differ in speed: the terminal speaks of "a break or a sender without power".
  It sees how long a bit lasts and could name the speed (`parts-io`, `world/terminal`).
- A diode the wrong way round across a coil: the advice is a resistor in series (`parts-base`, C020).

## The second exam: things that move

24 December, program of the fifth train (93cba603): 45 devices with one mistake each and 15 without, with motors, brakes, batteries, joints, cables and
buses. **36 are rejected, 1 is warned about, 5 are missed, 2 are named as left out, 1 could not be played**; `sim` refuses none of the right ones, `check` refuses
seven of them: six for the proof of the stop (`plan/stop/`), one for a level shifter that the compiler had put in itself (C004). Of the 37 messages 21 lead to the
cause, 8 half of the way, 8 do not.

The first exam again with the same program: **of 52 wrong devices 44 are rejected, 3 warned about, 4 missed, 1 is named as left out** (this morning 41, 2 and 9); its six
right ones pass `check` and `sim`. 32 of the 47 messages lead to the cause, 12 half of the way, 3 do not.

| what gets through | why | whose |
|---|---|---|
| a capacitor of a charge pump, or of the driver of an upper transistor, goes to ground instead of to its other pin | `need decoupling CP to CN 100nF` has been a word of the language since the fifth train, and **not one of 396 packages says it**; the model makes the upper supply without looking at the capacitor | packages with such pins: `parts-motion` (drv8301, drv8323, drv8701, half-bridge, h-bridge, stepper, three-phase, tmc2240, tmc5160, trinamic), `parts-power` (every converter with BST, BOOT or VBST, tps60403, the bq769x0); a test in `crates/nihilo/tests/packages.rs` that a part with such pins says it: `parts-base` |
| a clamp whose stand-off voltage lies below the full supply | the package has the 14 V only in a sentence, as a number the highest breakdown alone | `working 14V` as a rating of every clamp, and a rule in `check` that compares it with the highest voltage of the net: `parts-base` |
| two sources feed one net, one of them through a diode | C016 does not count it | `parts-base` |
| a motor of 16 A on a connector for 3 A | nobody judged the current of a contact in `sim`; it says P012 now, as `fab` does | done, `power-physics` |
| **an encoder stops answering, the firmware waits for it for ever and feeds the watchdog meanwhile, and the motor goes on with its last command** | the attacks on a bus owe nothing while they last (`During::Nothing` in `redteam/lists.rs`): "recovered by itself" is all one reads. The dangerous one of the five | `power-physics`: while a bus is held, whatever `safety`, `limits` or the scenario says about something that moves or heats still has to hold, or the finding says for how long the motor went on blindly |
| a pair of RS-485 that nothing holds at rest | the model says so in a remark, but a remark is no finding | J036 of `parts-base` is on its branch |

And of the 35 that are rejected ten do not learn why. A device that does the wrong thing has a part that knows it, and that part has to say it in one line
beside S001, as an agent reads nothing else:

| what the device does | who could say why |
|---|---|
| nothing turns, the driver sleeps, and steps arrive all the while | the model of the driver: "240 steps came while SLEEP was low": `parts-motion` |
| two sides of a serial line have different speeds | the receiver counts frames without a stop bit: "UART1 listens with 57600 baud, the shortest bit that came lasts 8.7 us, 115200": `runtime` |
| both transistors of a leg conduct for some hundred nanoseconds in every period | the judge of a leg between a supply and ground: "qah and qal were on together 21 000 times, for 340 ns and up to 61 A": `reader-sim` |
| a gate or a pin gets more than the source thinks, such as 4 V at an input that ends at 3.3 V | the pin: "BAT_SENSE rests at 4.0 V, its converter reads 3.3 V at most": `runtime` |

What the first exam still lets through:

| what | whose |
|---|---|
| 66 uF of ceramics on the 5 V of a USB socket, 10 uF are allowed: nothing adds them up | a rule: `parts-base` |
| no watchdog in a device that waters a garden and that nobody looks after: S018 speaks from 0.5 A on, this valve takes 0.3 A | the note follows what the load is (a valve, a motor, a heater), not how much it takes: `runtime` |
| the foot of a divider is let go to save current, and the input rests 0.65 V above its supply: 5 uA, harmless | nobody |

And what cost most on right devices: **J020 at four right emergency stops**; warnings that do not hold for them, C024 six times, S006 five, C022, C016 and J007 four each,
C025 three (`parts-base` for the C, `runtime` for S006, `machine` for J007); a draft of a small board that took 146 s in place of 4 (row 112 of `reviews/blind`, repaired on
`layers`' branch); and S001, whose help quotes the first two remarks of a run, whatever they are about: the line that names the wrong baud rate was hidden behind "and 7
more" (`runtime`: the remarks about the part of the broken promise and its neighbours come first).

The exam is repeated with a program of the last trains.

## The third exam: buses, pins and firmware

25 December, program of the seventh train (7de018d4). `stm32-comms` built 30 small devices with one mistake each and 8 without, and read the answers itself; nobody else
has looked. **13 are caught (4 by `check`, 8 by `sim`, 1 by `redteam` alone), 3 are only mentioned beside a green result, 14 are missed. None of the 8 right ones is refused.**

| what gets through | why it matters | whose |
|---|---|---|
| a CAN bus without any 120 ohm; one with three | works on the table, not in the machine | done by `parts-base`: C071; for cables between units J031 counted them already |
| the text of a flash read in SPI mode 1 | eight models take a word without looking at its mode (W25Q, MCP2515, MCP2518FD, ADS1220, ADS1256, ADS131M04, DAC8552, MAX7219) | `stm32-comms` |
| two parts drive MISO at once | the bus reads nonsense, and both outputs heat | `check` says C007 where the chip selects are one net or one lies on ground, now also of answers that go both ways (`parts-base`); who drives a net: `reader-sim` |
| the driver of an RS-485 pair is never released | nobody else can speak | `runtime` |
| DE of an RS-485 driver without a resistor | the bus is jammed while the chip is in reset | done by `parts-base`: C029 |
| TX of a serial line stays open for 200 ms after reset, into a level shifter | the far end receives rubbish | done by `parts-base`: a note, C013 |
| a sensor whose supply is off lives on through the pull-ups of I2C | hangs the bus, is damaged in the long run | `runtime` |
| firmware turns the pin of the debugger into an output | the second programming fails | the chips: `cortex`, `stm32-comms`, `esp32` |
| an EEPROM is written every 10 ms | worn out within hours | `parts-signal` |
| firmware waits for ever for a sensor that says nothing | the device is dead with a green light | a bus that falls silent, `power-physics` |
| `millis() >= next` | stands still after 49 days | `esp32`, `runtime` |
| a text says 65531 instead of -5 degrees | no scenario is cold, and the attack called it unharmed | `power-physics` |
| a GPS receiver at the wrong baud rate | nothing comes, nothing is said | `runtime` |

<<<<<<< HEAD
Beside them: a CAN controller behind a transceiver that sleeps is told that its frames were sent (`runtime`), C013 does not count capacitors that are drawn (330 pF at each
wire with 4.7 kohm pass, `parts-base`; counted now, by the bus and by the resistors that are added to it), and the documented way to share an SPI bus is refused with C007 (`stm32-comms`).
=======
Beside them: a CAN controller behind a transceiver that sleeps loses the bus after 256 errors and comes back by itself 3 ms later, as a real one does, but `sim` does not say
so, and firmware that asks every 100 ms never learns of it (`stm32-comms`; the first reading, that the simulator calls such frames sent, was wrong); C013 does not count
capacitors that are drawn (330 pF at each wire with 4.7 kohm pass, `parts-base`); and the documented way to share an SPI bus is refused with C007 (`stm32-comms`).
>>>>>>> origin/claude/trusting-ride-beymu0
