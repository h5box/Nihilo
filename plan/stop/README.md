# Where the proof of a stop (J020, J021, J024) says more than it knows

What follows first is what holds now; the first round, against 797a970d, stands below it.

## The answers, as decided on 24 December, 20:24 UTC

- **J020, an error:** a way to the net is left through ordinary parts: wires, contacts that stay closed, resistors, coils in the line,
  switches whose gate or coil the stop does not take away, at whatever levels the pins of the controllers give.
- **J024, a warning, "not proved":** only small ways are left: protection diodes and the inside of chips, what moves (capacitors that
  a pin pumps, coils that are switched, a beat from outside), leakage, a gate in the air. It names source, way and worst voltage,
  stands at the top of the report and of the page, and stops nothing. In doubt J024, never J021.
- **J021, proved:** neither is left. It is a statement about a drawing and no certificate.
- **J022:** the net had no voltage before the button either.
- **J023, seen in a scenario:** the button of the stop was pressed, `within` is over, and the net is still alive. An error whatever the
  scenario expects.
- **J025, the second witness:** firmware gone mad, in all controllers at once, while the button is pressed. (J023 up to 280d1b15.) A net
  that gets there only for moments, never longer than 20 us at a stretch and never for more than a hundredth of the time, is a warning;
  both limits are estimates of our own, and the warning says peak, longest moment and share.

A coil lifts something only if one of its ends is alive without any coil; then once more with what it lifts, until nothing changes.
"For good" is said only of a stop that latches, else "as long as it is pressed".

## The judge

    tools/judge.sh PROGRAM REGISTRY         # about 17 minutes on two threads; needs ngspice, python3 and rustc

First the 84 machines of `cases/` (67 until 25 December), whose truth ngspice knows, then random ones, solved by a program of its own. The last two lines count
false J021, J020 on right machines, and ordinary ways that get only a warning. **All three have to be 0.** `tools/cases.py NAME ..` asks
about single cases, with `-v` what the program said, with `--press` whether `sim` contradicts it. Which ways are small stands
in `SMALL` there. Nobody loosens a case to become green; a case that is wrong is told to whoever wrote it.

## The round of 25 December, 02:50 UTC: 6a2d46dc

The repairs of the round before hold: of the first 67 machines none is judged wrong any more (38 to refuse, 29 right), and among 2 668 random
ones there is no false J021 in 4 058 answers and no wrong J022 in 1 644. Only a quarter of the random machines could be asked in the time,
so that says little about rare causes. Refused although right: 32 of 937, and 41 more for which J024 is made.

But a reader who looked for them found 17 more machines by hand that are judged wrongly, 15 by J021 and 2 by J022. None of them comes from the
repair. Volts after the press, by ngspice, and what is allowed; `nihilo sim` contradicts 15 of the 17. (d) from the datasheet, (n) not simulated.

| case | true / allowed | what the proof does not see |
| --- | --- | --- |
| coil-behind-a-resistor | 63.4 / 6 V | **one part in between, and the neighbour is not seen** |
| coil-fed-through-a-resistor | 62.7 / 6 V | the same; J021 counts here on its own claim that the coil does not lift the net |
| coil-at-a-bridge-with-a-shunt | 23.2 / 15 V | the same, by 2 milliohm |
| boost-converter-with-a-shunt | 19.9 / 6 V, J022 | the same, by 2 milliohm |
| boost-converter-fed-through-a-resistor (n) | 17.6 / 6 V, J022 | the same |
| pin-behind-a-resistor-at-a-dead-regulator | 12.0 / 1 V | the same |
| pump-at-a-converter-with-a-shunt | 2.2 / 1 V | the same, by 2 milliohm |
| pump-at-a-converter-without-a-named-voltage (n) | 2.2 / 1 V | a converter is known only by the voltage that its net has by name |
| heater-in-pulses-and-a-slow-gate | 6.4 / 1 V | **10 ohm or less count as a wire, although something draws behind them** |
| rail-that-sags-as-a-pump | 6.0 / 1 V | the same |
| logic-supply-that-firmware-shorts | 5.0 / 1 V | the same |
| n-channel-on-a-moving-source | 6.0 / 1 V | **the capacitance of the transistor itself** |
| n-channel-behind-pulses | 5.1 / 1 V | the same |
| p-channel-behind-pulses | 3.7 / 1 V | the same |
| thermistor-at-a-gate | 12.0 / 1 V | **a value that a model or a machine sets counts as it stands in the package** |
| power-bank-behind-the-charger (d) | 5.0 / 1 V | the same |
| supply-set-by-the-machine | 2.2 / 1 V | the same, `set` of a unit |

`tools/mutate.py shunt DIR` puts 2 milliohm into each connection of the wrong machines, one at a time; 7 of 590 changed machines turn to J021 or
J022 by it, all at coils. It has to be 0. `tools/sweep.py DIR` asks every part of the registry alone.

## Second round: cff3b995

| | cd32a1bd | cff3b995 |
| --- | --- | --- |
| 67 machines by hand: false J021, of 38 wrong ones | 17 | **10** |
| J020 on right ones, of 29; incomplete lists, of 7 | 10; 3 | 12; 2 |
| random, nothing moves: false J021 | 6 of 68 335 | **0 of 11 947** |
| J020 on right machines | 1 107 of 16 682 | 234 of 2 994 |
| pins that toggle, the same 376: both | 56 of 650; 10 of 148 | 2 of 444; 42 of 210 |
| supplies in pulses, the same 200: both | 3 of 368; 6 of 77 | 3 of 352; 10 of 86 |

False J021 that are left, worst first; (o) ordinary, (s) small:

| case | true / allowed | what the proof does not see | does `sim` contradict it |
| --- | --- | --- | --- |
| adjustable-regulator (o) | 18.3 / 2 V | an LM317 keeps 1.25 V against ADJ, the proof counts against ground | yes |
| slow-gate-and-pulsed-supply (s) | 12 V in pulses, mean 6 / 1 V | a resistor holds a gate at its source only while the source stands still | if the pin toggles |
| pump-beside-a-minus-supply (s) | 5.0 / 1 V | ground gets among the nets with a voltage, and all pumps of that board are left out | if the pin toggles |
| gate-line-from-a-panel (s) | 5.0 / 1 V | an N gate in the air keeps its charge | no, there the gate loses it within a tenth of a second |
| beat-from-outside (s) | 5.0 / 1 V | a source beyond a plug swings | not tried |
| doubler-on-a-supply (s), pump-at-a-held-supply (s) | 8.3 / 6, 3.2 / 1 V | a net behind a diode of a supply counts as standing still | if the pin toggles |
| coil-at-a-bridge (s) | 23.2 / 15 V | the switches inside a motor driver make a step-up of a coil | with IN1 high and IN2 toggling |
| pump-at-a-converter (s) | 2.2 / 1 V | the switching pin of a converter moves by itself | yes, needs no firmware |
| six-cells (o) | 1.13 / 1 V | a full battery has 1.135 times its name, a lead one 1.2 | yes |
| thin-ground-wire (o), J021 names it | 5.0 / 1 V | a wire has resistance | no, wires are ideal there |

Right machines that are refused, the worst first: `coil-behind-the-button` (any valve, relay or contactor with its diode behind the
button) and `relay-that-holds-itself`, both new in cff3b995; `relay-on-the-minus-side`; `right-bridge-behind-the-button` (a guessed diode
from an input of a motor driver to its supply).

What the second witness needs: every pin driven by itself, one at 25 kHz with the others low and high, neighbours against each other; gates
in the air that keep their charge; the diodes that the proof guesses; supplies at both ends of their range; a look after the button is let
go. To blame no right machine: 10 kohm at the net, for without a load it keeps 4.8 V for more than 5 s, and the mean over some
milliseconds instead of the peak, for spikes of half a microsecond come through a transistor that is off.

# The first round: 797a970d

A reader who took no part in the work looked for machines whose net J021 calls dead although ngspice finds it alive, and
for machines that J020 refuses although nothing is wrong. Read and run at machine 797a970d; the line numbers are those of
`crates/nihilo-check/src/stop.rs` there. Every directory of `cases/` is a whole machine with `case.txt` (what is claimed, the
net, the limit, why) and `truth.cir`, the netlist that ngspice solved. 1 V is allowed where nothing else stands.
`[sim]`: the program's own simulator fails that stop, too. `[S002]`: it ends with "one piece is on there and another off".

## Proved dead, and alive

| case | ngspice | what is not looked at |
| --- | --- | --- |
| battery | 11.4 V | an element `battery` counts as 0 V (the simulator refuses it, too: S014) |
| supply-set-later | 24.0 V [sim] | every bench supply counts with its first value of 5 V, also on a net of 24 V |
| open-drain-at-a-p-gate | 5.00 V [sim] | an open-drain output that pulls the gate of a P channel low |
| usb-c-charger | 12.0 V | the same: the output GATE of an HUSB238 |
| light-at-the-gate | 5.00 V [sim] | the voltage across a light |
| diode-in-the-line | 5 V [S002] | the voltage across a diode |
| internal-pull | 5.00 V | the pull-up inside a part (`pull` is used nowhere, 307-311) |
| gate-without-supply | 5.00 V [sim] | a gate "holds low" after the same stop took its supply away (101-105, 322-325) |
| below-ground | -12 V [sim] | only the highest voltage is looked for, and none below 0 V (161, 558) |
| clamp-of-an-analog-input | 3.93 V [sim] | clamps of digital pins only (328) |
| half-of-the-threshold | 5.00 V [S002] | a piece at the datasheet's least threshold (22, 381, 393); 8 of 21 transistors may conduct below half of the model's |
| no-ground-wire | 5.00 V | two boards without a common ground wire count as one ground; J002 only warns (241-253) |
| two-switches-in-one-part | 5.00 V [sim] | pressing turns every switch of the part (397-402) |
| value-from-a-stimulus | 4.55 V [sim] | a thermistor counts with its first value (367) |
| chip-without-a-model | 5.00 V | a passive output is not joined with the supply of its chip (332-336) |
| feedback-through-a-regulator | 2.74 V | no diode from the output to the input of a linear regulator (386-395); its size is an estimate here |

Seen in random machines only: a pin counts with at most 1.1 times the name of its rail, even where the proof itself finds
more on that rail (28, 500-503).

## The list "this rests on" leaves out

`ground-wire-not-listed`, `plug-not-listed`, `wires-that-touch` (5.00 V each once it happens): a broken ground wire, a pulled plug,
wires that touch, resistors that break, diodes that short (203-206). A net that is dead anyway, the wrong one for instance,
gets J021 without a word about it.

## Refused, and the stop is good

J020 is an error and nothing is built from a machine with errors, so these stop a good design: `relay` (its coil is cut by the
stop, 404: the commonest right way), `load-switch` (TPS22918, ON held low), `bipolar-transistor` (413-423),
`n-channel-with-its-own-resistor`, `half-bridge-without-its-supply` (the gate is counted against ground, 473),
`capacitor-at-the-gate` (332-336), `button-at-the-pin` (a pin without resistance, 523-524).

## Random machines

70 471 machines of the core parts: 157 259 nets proved, 2 692 of them falsely (about 2 066 by the voltage of a diode, 544 by a
missing ground wire, 77 by a rail above its name); 28 175 refusals of the net that matters, 3 113 of them without an excuse. The
count is made again on every repaired version. The goal is no false proof.

## What we want of the repair

1. What the proof does not know counts as conducting and as a source, with the largest value that its description allows, in both
   directions; the proof names it. "Not proved" is an answer, "proved" with a gap is none.
2. After the proof says "dead", the program's own circuit solver looks at the stopped machine: every pin that firmware drives high,
   low and open, every supply at its highest. Where the two do not agree, nothing is proved. That alone finds the cases marked `[sim]`,
   and those marked `[S002]` if that code counts as "does not agree". It cannot find `no-ground-wire` (all grounds are one point
   there), `chip-without-a-model` and `feedback-through-a-regulator` (their packages lack the part that conducts), nor `battery` as
   long as the simulator does not know that element.
3. "Rests on" names every wire, plug, contact and threshold that one failure turns round.
4. Six of the seven refused designs pass. `button-at-the-pin` loses its J020 only: its C021 is right, 124.7 mA would run from the
   pin into the pressed button.
