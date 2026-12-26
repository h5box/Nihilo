# Machines that the proof still calls broken although they are right

For whoever goes on with `crates/nihilo-check/src/stop.rs`. All were made by `tools/stopproof` (README.md, "The judge"). To see one:

    cd plan/stop && NIHILO=PROGRAM NIHILO_REGISTRY= tools/stopproof show PROFILE NUMBER

(leave `NIHILO_REGISTRY` unset if the program has its packages in it). No false proof among them: these are J020 where the truth, solved
for direct current, says that the net is dead.

| machine | what the program says | why | worth a repair? |
|---|---|---|---|
| `all 209` | PC0 can lift EN of a regulator | the button joins EN with a pin that a transistor the wrong way round holds at one diode drop. The program lets one pin lift a node that another holds low, for it takes no divider between two pins | only together with `chips 139` |
| `chips 139` | a pin can lift a gate through a diode | the gate hangs on the output of a logic chip that is low then, some 25 ohms against the pin. The threshold counts a quarter, 0.3 V of 1.2 V, and the divider is not told | yes: the divider between two outputs with known `drive` |
| `all 30`, `core 55` | the transistor at the gate may stay on | the button pulls the gate low through a silicon diode: 0.6 V at a threshold of 1.2 V to 1.4 V. Only a quarter of the threshold counts as surely off | no, unless packages say the least threshold instead of a typical one |
| `moves 127` | the pump at -12 V may keep the gate low | the contact that parts the source is known, the gate is pulled by the pump: 105.9 V is a sum of all that moves | the number, perhaps |
| `moves 238` | the transistor at the gate may stay on | pressing joins 3.3 V with ground through two diodes in a row: a short, in which the drop at the contact is not known | no |
| `pulses 144` | no resistor holds the gate | a capacitor holds the gate down while the source rises: each beat of a pin gives a moment of supply. The truth for direct current does not know that; the program is right | no, a fault of the judge |

`right-line-that-rises`, a contact that opens and lets the input of an inverter rise, passes since 25 December, 21:30 UTC.

Needless doubts (J024 where the net is dead) that were looked at:

| machine | why |
|---|---|
| `core 114` | the net has 3 V by a pin through a resistor and a light, but only while the same pin is low for the gate: one pin counts as high and low at once |
| `core 42` | a voltage behind a Zener diode counts without what loads it: 1.12 V said, 0.23 V true |

Counted on 25 December, 11:40 UTC, with the program of c303ed5e9: 1614 random machines in six minutes, false proofs 0 of 2522, J020 on
right machines 20 of 502 (7 by pins without resistance, 4 by a diode that passes all volts, 4 by a capacitor, 3 by a P channel whose
gate a supply holds, `all 306`, not looked at yet; 1 each as `moves 127` and `moves 238`), needless doubts 99. By hand: 0 of 55 and 0 of 29.

Told by the makers of the arm, not looked at yet: a capacitor from the gate of a P channel to its source, in a switch for the supply of
the servos, takes the proof away ("can pull down its gate"), and so does joining `both.Y` of the hub with EN of its LMR16030.

Counted on 25 December, 22:00 UTC, with the program of 72d9b2a01: 2900 random machines in twenty minutes, false proofs 0 of 4404, J020 on right
machines 33 of 928 (9 by a diode that passes all volts, 9 by pins without resistance, 6 by a capacitor, 4 by a P channel whose gate a supply holds,
4 by the volts of diodes, 1 as `moves 127`), needless doubts 174. By hand: 0 of 55 and 0 of 30. 82 of 19308 ordinary ways get only J024, and `chips 208`,
`all 377`, `chips 370` say the same with 547e5050e.

**The arm lost its J021** with the relays of joint24 (279d14c70), and nobody saw it: `examples/arm6` says J024 of all three drives, "nothing limits how high
ENABLE is". One joint and the hub show it in 2 s. Each of three things does it alone, and all have to go for J021 to come back: the coils of the relays, which
give back into a Zener diode above the supply (`bridge` knows only diodes of a transistor); the contacts between bridge and motor, whose far end has no diode
of its own; and the pin `ask`, which feeds a phase from 3.3 V through 1 kohm, some 3 mW, while `lives_on` wants a single supply. The circuit does no harm by
calculation: what a coil gives back came from the supply, an end behind an open contact touches nothing, and 3 mW do not lift a supply with 70 kohm at it.

How each of the three could go, read from `boost`, `bridge` and `lives_on` on 26 December, nothing of it written yet, and what would make a false proof of it:

1. *A coil that gives back into a Zener diode above its supply.* `bridge` asks for a sure diode from the switched end to the supply. A way there through diodes that break
   down on it bounds the end as well, at the supply plus the sum of what they break down at, a tenth more, and their ohms times the most that the coil carries, volts by
   `dcr`. The end needs that as a `Way` from the supply, not `BELOW_GROUND` alone: behind it hang gates that bear less. *False proof:* a Zener diode of which a
   machine or a stimulus sets the volts; one behind a resistor; one to another supply than that of the coil.
2. *A contact between a bridge and a motor.* Its far end has no diode when it is open. The end may pass if every way from it but the coils leads through contacts, and each to a node that
   has both diodes. *False proof:* anything else at that end, a resistor of a megohm included, for it carries what an interrupted coil makes; and a `cuts` of that net itself.
3. *A weak feed from another supply.* `lives_on` wants none. One through a resistor brings no more than V²/4R, and a supply with a resistance to ground of its own is not lifted beyond the root of
   that power times this resistance. If this is less than what the net is named for, it does no harm. *False proof:* several such feeds, which add up; a load that a transistor or a contact can take away.

Each wants a right and a wrong machine in `cases/` before the first line is changed, and `tools/judge.sh` afterwards.
