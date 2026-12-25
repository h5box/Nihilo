# Two more devices of strangers, to be moved to `examples/blind` in the ninth train

The directories go to `examples/blind/`, the rows and paragraphs below into its README.md; then this directory goes.
`nihilo.lock` is that of the eighth train: refresh it (E012).

ROWS (after hand-warmer):

| `busbar-thermometer` | watches one joint of a busbar in a switchgear cabinet and tells a PLC over Modbus RTU; a dozen on one pair of wires | 61.5 x 38.8 x 22.3 mm with its plug | 11.51 USD at 60 | 15 scenarios, 231 attacks |
| `gripper-board` | five buttons and a USB console for the two bus servos of a gripper, with an emergency stop that needs no firmware | 85 x 54 mm, a bare board | 15.09 USD at 10 | 9 scenarios, 354 attacks |

PARAGRAPHS (at the end):

## busbar-thermometer: fit, with remarks

The wish: a module that hangs, loses its supply or breaks must never again silence the others. Measured by the judge, with a transceiver, a chip and a supply made to fail in twenty ways: a
module in reset, without supply or with its 3.3 V shorted leaves the line alone; one that hangs while it sends lets go after 54 ms, because a circuit limits the time and not the firmware, and answers again
after two seconds; 24 V the wrong way round for ten seconds does nothing. A sensor that is torn off reads 32767 within 1.1 s and never an old number. By the maker's formula the reading is between 0.4 K low
and 2.4 K high from 25 to 130 °C.

Weak spots. The transistor or the transceiver that dies with the sender switched on silences the whole line until somebody unplugs the module; the hand-over does not say so. With the inside at 79 °C or more (cabinet at
60 °C, bar at 130 °C) a diode leaks so much that answers of two or more registers lose their end; the temperature alone still arrives. The simulator does not see this: its diodes do not leak more when they get hot. The
three degrees rest on how the designer read one curve of the sensor's datasheet, and nobody has held a real one before a bar of 40 mm. More than half of the price is the sensor, at the price of a broker.

## gripper-board: fit

Measured by the judge: no movement in the first five seconds after power-on, not even with the switch of the servos' supply held on; the stop button takes the voltage from both servos in 0.3 ms at most, also while
the chip is in reset or hangs; after its release nothing moves until somebody presses a button on the board. A servo cable that comes off is named in 0.26 s. The soft grip holds a paper cup with 1.7 N, the hard one
a bottle with 14 N for a minute without change.

The judge found four gaps, and the designer has mended them since: a wrist turned by hand had gone the wrong way, the stop had first said "too much current", and the hand-over had promised a soft grip for hard things as well
(it is 3 to 6 N there). The changed firmware went through the whole `nihilo fab` on 25 December: 354 attacks, and its test of finished boards finds 42 % of 476 mistakes. Since then the simulated servos have the friction that others have measured; with it every scenario passes. Still open: two wires to the stop button that chafe through and touch make it useless, and nothing on the board can tell.
