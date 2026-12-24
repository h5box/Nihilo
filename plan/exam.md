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
