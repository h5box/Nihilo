# Where the proof of a stop (J020, J021) says more than it knows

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
