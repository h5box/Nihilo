# A finished board as one part of something larger

What for: many finished boards, put together into a cabinet, an arm, a line, a building, and played as fast as the clock. Today each board is computed down
to its last capacitor. A second of `examples/arm6`, four boards, takes some 130 s of one core; twenty boards would take ten minutes.

That it can be done was seen on 26 December. For a page on which one can press its button, the circuit of `examples/sentinel` was made simpler by hand, and its firmware
was not touched. It runs 123 times as fast as the clock in place of 1.7 times, and its text, its pictures and its tones are the same.
How, and how a program could have known each step by itself, stands in [page/README.md](page/README.md); the circuit that solves nothing was `page/src/plain_circuit.c` (commit 0e7fe6d7b).

## What it is

A board in its **small form** is its firmware, its plugs as the world sees them, and what people see and hear of it.

The firmware runs in one of two ways.

- **As it is flashed**, instruction by instruction, wherever it touches a register of its chip itself.
- **From its own source, compiled for the computer that simulates**, wherever it asks its chip for nothing but the functions of `hal*.h`. Then its instructions take no time, and
  a call takes the time that it has on the chip: a frame its bits, a page of flash its erasing. What this cannot see is said with the form: a program too slow for its own beat, a stack
  that runs over, an interrupt between two instructions. The full run sees them, and has.

A motor needs the second way. Instruction by instruction the control of `joint24` takes 25 us of a processor for each of its periods of 50 us, before anything else of the board is
computed. Compiled for this computer, with a bridge of mean voltages and its motor, the same control takes 0.2 us: sixty joints run four times as fast as the clock on one core
([small/joint_native.c](small/joint_native.c), 26 December; a measurement of speed, not yet held against the full run).

| stays as it is | becomes simpler | goes |
|---|---|---|
| what the firmware does; timers, converters, buses with their bits where a plug or an eye can see them; pull-ups and what else decides a level | a supply: fixed volts, how it starts, the loss that the full run has | capacitors, clamps, beads and curves of diodes that no plug and no input of the firmware notices; the single bits of a bus that stays on the board: a frame is handed over whole, at the time at which it ends in full |
| limits of current on which the firmware or a breaker acts | a bridge with its motor: the mean of its pulses on resistance, coil and turning motor, and the current that the converter reads | |
| sensors, with what the world does to them | a relay: contacts and their delays. A sounder: its tone | |

A plug has the volts that it bears, the current that it takes at each of them and with what the firmware does at that moment, what a braking motor gives back, what rushes in
at the start, and its messages. The resistance and the coil of the wires stay in the cable.

## To look at and to judge are two things

A wish of the owner, 27 December: what people watch has to be fast, and may be coarse; whether something is right is asked of the exact run. Until then a motor in its small
form had to say what the full run says, period of 50 us by period, while a machine of many joints was played. That is what made machines slow, and nobody who watches a robot sees it.
So whatever has a motor is taken apart:

| | what is computed | how fast | what it may say |
|---|---|---|---|
| **watch** | the bodies, the plan of the machine, and each joint as a few numbers: stiffness, damping, delay, the limits of torque, speed and acceleration, loss and play of the gear, warmth, and how all of that follows its supply | a machine of 32 joints several times as fast as the clock on one core | how it moves. Never that it passes: each picture and each number says that it is for watching, and how far such a joint was from the full one when it was made |
| **judge** | one joint alone, in full, or with every pulse, through the worst seconds that somebody has watched: the torque, speed and supply at this joint, written down while the machine moved | as long as it takes, all joints side by side on as many machines as there are | everything that is said today |

- The numbers of a joint come out of runs of the full joint, once for each kind of joint and not for each machine (`nihilo_motion::reduced`, `rt/nh_reduced.h`). Beside them stands how far they are apart, in degrees.
- What joints do to one another stays: the volts at the end of the cable, by the sum of the currents, and the time that an order needs on the bus.
- The way back is the point of it: a joint that is asked for more than its numbers were made for is named with its second, and that second is what `judge` plays.
- A learned gait needs thousands of machines at a time. The joint is a function without a pointer or a branch over its past, so that a graphics card can step it beside the bodies. Which program does that is
  open; nobody has tried one here.

Measured on 27 December on one busy core: 40 joints of a few numbers 500 times as fast as the clock at steps of 1 ms, 60 joints with the real control of `joint24`, compiled for this computer, twice
(four times when nothing else runs), and in MuJoCo a body of 32 hinges with two feet on the floor 54 times. A run of `examples/arm6` in full takes some 130 s for one. What electronics add to how an arm moves was measured on 25 December:
0 to 2 mm at the hand, the servo the rest ([docs/CONTROLLER.md](../docs/CONTROLLER.md)). `nh_reduced` was held against a simulated servo so far, 0.3 degrees apart at most, not against `joint24`; and it knows no loss of a gear.

Boards without a motor stay with the rules below. What they have been given for a board with a bridge (four full runs, the noise off, seven spoilt forms) is kept for whoever wants
the small form of a single joint, and holds no machine up any more.

## Who makes it

The program, out of a board that has passed; nobody writes one, and whoever designs a device need not know that it exists.

1. It takes away and replaces by rules, and each rule says why it may: nothing that a plug, an input or an eye notices hangs on this part.
2. It plays every scenario of the board twice, in full and small, and writes the difference beside the form: text, pictures and tones equal; messages equal and how many
   microseconds apart; the current at each plug; torque and speed of each motor.
3. It writes down the range that the full runs have seen: volts, amperes, degrees, speeds.

The form belongs to the hash of source, firmware, packages and program, and is made anew when one of them changes.

## In something large

- All boards are small, unless one is asked for in full (`--open j3`).
- A board that leaves its range is told with place, time and number, and is played in full from then on, or the run begins again with it open. A short circuit, a cut wire and a supply that breaks
  down open every board at that cable. No result of a board outside of its range is shown as if it were good.
- Attacks, the heat of single parts and tolerances stay with each board alone, where they have been judged. The large run judges what only the whole can do wrong: the supply along the
  cables when all start at once, load and order on the bus, what happens when one is missing, the stop, the way that the machine moves.
- A machine may stand in a machine: a cabinet of twenty boards, a line of ten cabinets. Names get one more stroke, `line/cabinet3/pump`.
- Price, weight, the amperes of the main supply and the list of cables add up over all levels.

## When it is right

| | played | has to hold |
|---|---|---|
| 1 | `sentinel` and three blind devices without a motor, alone | in all their scenarios: every promise, the words and lines of the text and their order, the pictures, tones and messages as in full; numbers as said below; the current of the supply within 5 %; 30 times the clock on one core |
| 2 | `joint24` for watching: a few numbers, made from its full runs | it says how far it is apart, also in a run that it was not made from: 1 degree at most, torque within 10 %; 100 times the clock on one core |
| 3 | `arm6` for watching, then a made-up body of 32 joints | twice as fast as the clock on one core, the hand within 5 mm of the full run in `move`; the worst second of a joint is written down, and `joint24` alone plays it in full |
| 4 | 60 modules of `blind/busbar-thermometer`, as many as its owner wants, at one cable of 60 m, with the one that reads them | as fast as the clock; one is dead, one wire is cut, two have the same address: as four modules in full say it |
| 5 | small forms spoilt on purpose: half the loss, a wrong delay, a range too wide, a message too late | the comparison refuses each |

**Numbers.** The full run itself, played coarsely and finely, prints another last digit in 8 of the 13 scenarios of the hand warmer: two voltages may be as near to each other as one likes, and
lie on two sides of a step of the converter. So what is compared is what goes into the firmware. Each reading of a converter is the same as in full or one step beside it, and farther
only where the two full runs are as far apart at the same input, which the program measures and shows. A number in a text or on a display may differ only after such a reading, and it is told how many
do and by how much. The first version of this table asked for equal digits; that was partly luck, and is no mark of a good form.
How far a printed number may go with one step of its converter, two more full runs say: in one every reading is a step higher, in the other a step lower. They count for the
numbers in a text and for nothing else, not for moments, not for promises, and the report says in how many scenarios they were needed. (Added on 26 December after a first look:
the hand warmer prints a step as 4 mV.)

**Moments.** Where in the beat of the firmware a wire is cut or a stop is pressed is chance in life, and a machine that runs into something hangs on it. So where a scenario
differs, it is played at four moments: all its events later by 0, 187.5, 562.5 and 625 us, within the 1 ms by which a line may come earlier or later anyway: each in another part of a beat of 1 ms, and of one of 50, 100
and 250 us as well. The full run and
the small one are both played at each. What the small runs have told lies within what the full ones have, and one step beyond at either end; each promise is judged alike at
the same moment. A promise about which the full runs do not agree among themselves is listed as such, neither kept nor broken. Noise may be put on a converter only as large
as its datasheet says, and hangs on which conversion since the reset it is, in which converter of which chip, not on the time: else a start 27 us earlier makes other noise from beginning to end.
This was fixed on 26 December before anybody had looked at what it makes of `joint24`, and is not widened after a look. One thing was changed after one, and it does not widen it: the four
moments were 0, 250, 500 and 750 us, which all fall on the same phase of the 50 us in which `joint24` controls its motor, so that nothing was moved at all. Whether it is too wide is seen
at the forms that are spoilt on purpose, line 5: for `joint24` half the resistance of the transistors, twice the delay of the relays that brake, 2 % of the current that is
measured, 3 % less torque for an ampere, a message 2 ms late. Each has to be refused in one scenario at least.

**From where a reading is counted.** A second thing was changed after a look, on 27 December, because two of these rules spoke against each other: a line may come 1 ms earlier or later, but
the reading with the same number since the reset had to be the same, although the small form is 23 us ahead and its motor began to turn in another beat of that count. So readings are
counted anew from each event. An event is what the firmware does to the bridge (on, off, braking) and what the scenario changes outside from one moment to the next (a wire, a
short circuit, a load, a stop). The k-th reading after an event is held against the k-th after the same event in the four full runs: between the lowest and the highest of them, and one step
beyond at either end, as before. No reading is excused because its neighbour would fit. The events have to be the same ones in the same order, and from what the scenario does to what the
firmware answers it takes as many beats as in one of the four full runs. Before the first event it is counted from the reset, as before.
That does not make the band wider, but it forgives a shift that was not forgiven before. Whether it forgives too much, two more spoilt forms of `joint24` have to show, and both have to be
refused: a motor that begins two beats too late, and a coil with a tenth less inductance.

**What the full run makes of itself.** A third change, and the last one, on 27 December: the simulation had put four more full runs, all events some hundred microseconds later, in the place
of the small form, and the comparison refused each of them as well. As soon as the motor turns, 0.6 of a step of noise goes through the control into the current, and two draws of
noise cannot be held against each other reading by reading. So for a board with a bridge:

- Numbers, which are the readings and what a message or a text says of them, are compared with the noise switched off in both forms. That the noise of the small form is the same
  function of the same size is a test of its own. Promises, words, order, moments, the torque and the current of the supply are compared with the noise on, as before.
- The four more full runs are the measure. From the first pulse of the bridge on, counted over all pins and all four moments together, twice as many readings of the small runs may
  lie beyond the range of the four full runs and one step as readings of the measuring runs do, and none more than one step farther out than the farthest of those. Where the
  measuring runs have none, the small ones may have none. The same holds for the numbers in messages, a step being the last digit. The report shows both counts, so that everybody sees how sharp
  the comparison is.
- Before the first pulse, and for boards without a bridge, nothing of this holds.

**Three things that the table did not say,** written down on 27 December after a look at 27 boards that the author of the small form has never seen:

- A converter is a converter wherever it sits. What an INA226 or an ADS1115 sends over its bus is a reading like one of the controller's own, and is held to the same step.
- A line that begins with `env:` is said by the simulation about the circuit, not by the firmware, and no firmware can read it. It has to come in both forms, with the same words in the same
  place. Its numbers, such as the volts per millisecond at which a supply comes, are held to 5 %, as the current of the supply is.
- Two currents of a supply or of a cell that are less than 1 uA apart are the same. That is no word about a battery that has to last for years: what it lasts is judged in the full run.

**Two rules more, and both only refuse more,** 27 December, after the seven spoilt forms had been held against the rules above: 2 % of the current that is measured got through,
for the control of the joint brings its reading back to what it should be, and the torque is wrong instead. So for a board with a bridge, with the noise off:

- behind the first pulse the mean of each channel of a converter over 10 ms is the same within one step or twice the difference among the full runs, whichever is more;
- the mean of the torque over the same time is the same within 0.5 % or twice the difference among the full runs. The form that is right is 0.01 % off, the one with 2 % less current
  2.3 %. Line 2 of the table keeps its 2 % for the scenario as a whole.

**Which full run.** The judge of a bridge is the run that computes each pulse (`sim --exact`). The full run that takes the mean of the pulses had a mistake of its own, which the small form
brought to light: at a new width of the pulses the volt-seconds of the first half period were missing, 23 steps of the current. It is repaired; the three are within three steps of each other.

**The moments once more, and a noise that had stayed on,** 27 December, after a joint whose shaft stands still had been refused for the position it sends. No factor and no step
was touched; three mistakes were repaired:

- The noise of the encoder was no stimulus, so that "with the noise off" it was still on: a step of its 14 bits is 26 of the position in a frame. Full against full was refused in a third
  of the cases. Now it is one, and a shaft at rest is told as one number in every run.
- The firmware of `joint24` computes its speed in every fifth period of 50 us, and it begins to turn in one of five ways, by where in these 250 us it is told to. The four moments lay at 0, 12.5,
  25 and 37.5 us of them, and showed one way: that is why a fifth full run lay beyond the four so often. The moments are now spread over 50, 100 and 250 us and 1 ms, the measuring ones between them.
- Neighbouring bytes of a frame that differ were taken for one number even where they are a position and a speed, and the sign of the second then hid how far off the first was. More than
  four bytes are now held word by word. That refuses more.

**The supply in a frame: red, loosened, taken back, and an old rule that had been left out,** 27 December. After these repairs `silence` of `joint24` was still red, the form that is not
spoilt, with the noise off, at each of the four moments: in its first frame the supply is 2398 in the full run and 2400 in the small form, 23.98 and 24.00 V. A step of the converter is 1.3 of these units,
and a frame may differ by 1.

- What was measured, 0.137 s after the start: the pin is at 1.527568 V in the full run with coarse tolerances, at 1.527588 V in the one with fine tolerances and at 1.527588 V in the small form. An edge
  of the converter lies between, less than 1 uV below the first at its nearest. The full run with fine tolerances says 2400 as well. The coarse one had not followed a step of 0.28 mV of the supply, within what
  it is allowed. So the small form is not off.
- What was done first, and was wrong: in c59dbce2f a frame was allowed to go as far as a step of the converter takes it. That is a wider rule, made after a look at what was red, and is what this document
  says is not done. It has been taken back; a frame may differ by 1, as before.
- What was left out: "of the full runs with coarse and with fine tolerances it is enough to be the same as one" was written down on 26 December, and with the noise off no run with fine tolerances was
  played. Now the first of the four moments is played so as well. It counts before the first pulse alone, at all four moments, as with the noise on; what is counted behind the first pulse is untouched.
- With that the form that is not spoilt passes, and the seven that are spoilt are refused. A test spoils this frame by 2 more, 2402, and that is refused.

**The fine run at all four moments, and what an instrument says itself,** 27 December, asked for by who makes the small form and allowed by who judges. For boards without a motor.

- What was measured: the converter of `examples/blocks/scale` has 24 bits. In `ends`, with all events 625 us later, it tells 218678 in the full run with coarse tolerances, 218740 in the exact one and
  218738 in the small form, 15 ms after its load has changed. The small form was refused for being right. The fine run was there at the first moment only.
- What was done: where the small form differs at one of the other three moments, the full run with fine tolerances is played there too, and it is enough to be the same as one of the two. It is the rule of 26 December
  at three more places, one more truth and no wider step.
- An ear beside a loudspeaker says its watts with two digits. 0.013505 and 0.013469 W, 0.3 % apart, became 0.014 and 0.013, and no converter stood before them that could have excused it. One in the last digit
  of such a number is allowed now, for instruments of the `harness` that say words of their own; what the firmware prints is not touched. The same ear was 3 % off before its amplifier said that it tells 5 uV apart: that was repaired and not allowed.

"Twice" and "one step" were written down before anybody had seen a run without noise. If one of the seven spoilt forms gets through, this comparison is void and the small form of
`joint24` counts as not proven. It is not changed once more: what is red then is told as red.

### Measured on 28 December, with the program of 9cb71bace

- **40 boards that nobody of the makers had seen:** 37 the same as in full, one differs (an INA226 between two of its conversions), one is refused (S042, a bridge without a coil), one was not through
  after two hours on a busy machine (31 of 35 simulated seconds) and is not judged.
- Since 29 December an INA219, INA226, INA228, INA237 or INA3221 gathers over all of a conversion, in full as well: before it looked at four moments of it, and where one of these fell
  beside a jump or a pulse decided over some steps. usb-host, tps7a91 and xc6220 still differ: what repaired them was taken out again the same day, for with it the production test missed
  an open ground pin of a regulator. It has to come back without that.
- **The test boards of all 745 packages:** 698 the same, 44 differ or are refused, 3 not through in a quarter of an hour (bq24650, bq25756, firmware/joint-buses). The day before 73 of 304 had differed.
- Refused, and rightly told (S042): drv8301, lm27313, mt3608l, tlv61046a. Really wrong: lmr16030 `into-load`, 4.966 V in full and 1.227 V small; usb-host `pulses-below`, 5 V and nothing; tps7a91 and
  xc6220 `dropout-and-off`, 0.1 uA and 0.8 uA; tps61023, sy8089, 15 to 25 mV; tps2595, another chip opens first; the thermistors and gauges, a few counts.
- Some are the ruler's: averages of 0.0000 V and 0.0000 V differ in transistor/bipolar and motor-driver/three-phase. It is not loosened after a look; whoever changes it says before what is noise and why.
- Nobody is misled by a board of these: `nihilo small` says S043 or S042 and gives no small form. Eleven of the 47 are about motors.

## In which order

It goes into this week by a wish of the owner, 26 December. Until always means 17:30 UTC, in time for the merge.

| until | what | who |
|---|---|---|
| 28 December | boards without a motor: the rules, the comparison, the range, and a word on the command line that plays a device in its small form; line 1 of the table above, and what of line 5 concerns it | simulation |
| 29 December | a joint as a few numbers: line 2, and a machine that is played with such joints: `arm6` of line 3 | simulation makes the numbers, robots the machine |
| 30 December | a machine in a machine, names over several levels, and what adds up: price, weight, amperes, cables; line 4 | robots; simulation for the run |
| 31 December | a body of 32 joints for watching; the worst second of a joint goes back to the full run: the rest of line 3; line 5 for boards without a motor | robots, simulation |
| afterwards | where no rule finds the small form of a part, its package brings one, and what it lacks is told by name | parts |
| from 27 December on | the page on which a device can be tried is made from the small form by one command, from the sample in [page](page/README.md): the boards have hands free earlier than thought | boards |

The same input gives the same bytes here as well, with any number of threads. The full run stays what it is and stays the judge: nothing is said to pass because its small form
does.
