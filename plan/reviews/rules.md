# Which of these defects Nihilo could have told

From the reviews of `joint24` (J1 to J11) and `arm-driver` (A1 to A16); the numbers are those of their findings. Codes as in docs/DIAGNOSTICS.md.

| Defect | Told today | Rule below |
|---|---|---|
| J1 brake pumps the bus up, J2 the bus is measured too late | no | 5, 9 |
| J3 20 A laid like a signal | no: P003 judged the 4.9 A that the scenarios reach | 1, 6 |
| J4 sense pins on the ground net | no: P008 passes over the shunts of a motor driver | 3 |
| J5 offset of 4 A against a limit of 3.2 A; J8 ripple of the electrolytics | no | just missed |
| J6, A5 no fuse | no | 2 |
| J7 interrupt without reserve, J9 limits above the ratings | no | none: they stand in the firmware |
| J10 board without holes | no | 10 |
| A1 servos for 7.4 V | C003, if the source names them (tried) | none: what people plug in stands nowhere |
| A3 HOLD is not watched | no | two events, see the end |
| A2, A13 jumps after a stop, goes on by itself after a reset | no | 8 |
| A4 restarts into a short, A6 and A7 closing and opening it | no | 5, 9 |
| A8 12 V beside the data wire, A14 cable of the stop at a pin | R003 and R002, but only in `redteam` | none new, see the end |
| A9 12 A through a contact for 3 A | no | 4 |
| A10, A12 torque limit and mode of the servo | no | none: the model has the same gap as the firmware |
| A11 copper of SOURCES | P003, after a minute of `fab` | 1, in a second of `check` |
| A15 monitor loses its settings | no | none; an attack could: every chip with settings starts anew |
| J11g, A16a, A16b charge pump, flying capacitor, strapping pin | no | 7 |

## Ten rules, the best first

**1. A way for power that nobody called one** (`check`, small). *When* a net without volts joins at least two of: drain or source of a transistor for 5 A or
more, a shunt of 10 mohm or less, a contact for 10 A or more, a phase of a motor. *Says* "SOURCES lies between two transistors for more than 100 A and is laid
like a signal, 0.2 mm wide: write `net SOURCES 12V`". *Not* about gates, taps of shunts, bootstrap pins, or a net with one such end only, as behind a small
transistor that switches a lamp. Finds J3, A11. One word in the source silences it for good.

**2. Nothing melts** (`check`, small). *When* no fuse, eFuse or PTC lies between a plug for 5 A or more, or a battery, and the first transistor, regulator or
electrolytic. *Says* "a short behind `power` gets whatever the supply has: a fuse at the plug, or say that the supply limits, and to what". *Not* about USB,
supplies that are said to limit below 5 A, a fuse that is named in the cable, or a board behind another one that has it. Finds J6, A5. Needs parts of class
`fuse`; C022 knows the class, `registry/` of both branches has none.

**3. P008 for every shunt** (`fab`, very small). *When* a pin that a package marks as sense input lies on a net of an area or of a load, and the shunt of 10
mohm or less has no tap of its own on that side. *Says* what P008 says, for motor drivers as well. *Not* below the 1 % that P008 has already, nor for
transistors that measure inside. Finds J4.

**4. All of it through one contact** (`check`, small). *When* parts off the board hang on a net that has sockets, and the source does not say on which. The
rule adds their largest currents and compares them with one contact. *Says* "six servos take up to 16 A from VSERVO, a contact of `j1` bears 3 A: say which
hangs on which". *Not* when the sum fits one contact; with named sockets each is judged by what flows in it. Finds A9.

**5. A supply better than any that can be bought** (`sim`, medium). *When* a supply of the harness gives more in a run than the amps that it names, or names
none, like `world/bench-supply` and the arm's `Mains`: both are ideal sources behind 50 mohm. *Says* "`supply` gave 77.6 A in `shorted`, its text says 5 A:
with `amps 5A` it gives up as a real one does". The same the other way round: it took 8 A back, and most supplies take none. *Not* about batteries that name
their resistance, nor the first 20 us while capacitors fill, for cables have no inductance here. Finds A4 at once, and J1, A6, A7 as soon as the scenario runs
with a real source.

**6. The current it was made for never flowed** (`sim`, small). *When* the source names a current (that of a motor, `supply-current`; nets have no word for it
yet: `net VBUS 24V 20A`) and no scenario brings half of it. *Says* "VBUS is made for 20 A, 4.9 A were the most in any scenario: P001, P003 and S003 have
judged that". And P003 takes the larger of the two. *Not* about ratings of parts: a plug for 15 A is no wish for 15 A. Finds J3, half of J5.

**7. C015 for any two pins, both ways, and for resistors** (`check`, small; the work is in the packages). *When* a package says what belongs between two pins
(VCAP and VS 220 nF, or ten times the gates that hang on it; CPH and CPL 47 nF) or at a strapping pin (IO2, 10 kohm up), and the source has less than half of
it, more than twice, or nothing. *Says* the value, the document and the page. *Not* within the range that the document gives, nor where it leaves the pin open
to choice. Finds J11g, A16a, A16b.

**8. It goes on by itself, and faster than ever** (`redteam`, medium). *When* supply, USB or a reset went away and came back, and a shaft then turns more than
1.5 times as fast as it ever did in the undisturbed scenario; as a note, when a motor, servo, heater or relay starts again without a button. *Says* "after USB
came back `lift` runs at 222 degrees/s, 106 before". *Not* about fans, pumps and lights, nor a device whose source says `starts by itself`. Finds A2, A13,
half of A4.

**9. Pulses** (`sim`, medium). *When* the worst mean of volts and amps over 10 us, 100 us, 1 ms and 10 ms passes half of the line in the transistor's diagram,
or a clamp takes more than half of its pulse energy. *Says* "qswitch: 25 A at 8.3 V for 0.5 ms, its diagram allows 21 A". S003 sees only the worst second, and
in that one there are 0.1 W where 238 W flowed. *Not* about edges shorter than the shortest line; parts without lines are listed once. Finds A6, A7, the clamp
of J1. The lines have to be read from diagrams, and the package says so.

**10. Nothing holds the board** (`check`, very small). *When* a board has a plug for a cable but neither `screws` nor `hole` nor an enclosure. *Says* "60 x 60
mm with four plugs and no hole: `screws "M3" inset 4mm`". *Not* about boards that stand on pin headers or have pads at their edge. Finds J10; of the other
examples it would name the two boards of `lever`, and rightly.

**Just missed.** Offset of an amplifier divided by its shunt, in ampere, against a tenth of the smallest limit (J5; silent where the firmware takes it off at
rest). An electrolytic at a bridge whose package names no ripple current (J8). R times C at an input without Schmitt trigger against its 10 ns/V (J11f, A16j):
true, but mostly harmless, so a note at most.

## What no rule tells

**It is said, but nobody hears it.** A8 and A14 stand in the report of `redteam`. `fab` ends at its first error (P003) before it gets there, and all 572
attacks take more than half an hour. The cheap ones first and always: one wrong wire for each pair of neighbouring contacts, one spark for each contact, about
30 attacks.

**One blow is not enough.** The worst findings of both boards (J1, J2, A2, A3, A4) lie in what happens *after* the first event: the brake after the supply is
gone, the heat after the stop, the button after the program has gone on. `redteam` strikes once and looks. A second blow while the device is stopped or holds:
heat, supply away and back, USB away and back, button; 4 x 4 pairs, one scenario. And for a device with an emergency stop: every transistor and gate in its
chain dead in turn; the stop must work, or the device must say that it does not.
