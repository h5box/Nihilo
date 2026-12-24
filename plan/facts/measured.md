# What others measured on real hardware, and what Nihilo says to it

State: 24 December 2026, an hour of work. We measured nothing: others did, and our own models were driven,
unchanged, under their conditions. "Ours" is the main line at c4f364b1; "power branch" is `claude/nihilo-power-physics`
at 2aa3ce55. Marks: **[R]** read off a curve or a picture · **[C]** our arithmetic · **[E]** an estimate · **[S]** quoted
by a search, page not read. No source carries a licence for reuse unless one is named: read it, do not commit it.

## 0. What it comes to

| | thing | measured | ours | |
|---|---|---|---|---|
| 1 | 1 µF, 50 V, plugged into a live cable of 18 V | 56 V | 18 V; with an inductance in the cable 251 V (70 V by the maker's curve of our part) | wrong both ways |
| 2 | one via of 0.25 mm with 8.55 A | 44.5 °C | P003: 726 °C; our solved board: 49 °C | false error from 2.1 A on |
| 3 | thin track at 6 A until it melts | 2.75 s | 12.4 s | **unsafe side** |
| 4 | track 5 mm wide at 8.55 A | 15.5 K | P003: 6.4 K; solved: 16.3 K | **unsafe side** |
| 5 | AMS1117 on six boards of its maker | 55 to 80 K/W | 86 to 117 K/W | +46 to +68 % |
| 6 | TO-252 on 19 boards | 30 to 131 K/W | as our packages have it +110 % on average; with 3 K/W inside −4 % | one number is missing |
| 7 | five of these boards, seconds after power came | 7 to 132 K | −6 to +18 % from 10 s on; a bare land up to twice as warm | right, or on the safe side |
| 8 | SOT-223 on a large board, 16 layouts, two series | 39 to 136 K/W | +17 and +55 % on average | not explained |
| 9 | thickness of tracks ordered with 35 µm | 62 to 64 µm | 35 µm | resistance up to 1.8 times too high |
| 10 | nine SO-101 arms with six servos each | - | 0.4 to 1.0° away from the real angle | right for servos of 12 V |
| 11 | printed cycloidal gear, output over input | 0.14 to 0.98 | 0.9 at any load | right from 3 to 14 Nm |

What is solved (boards at rest and while they warm up, servos) holds, but for 1.6. What fails are rules and numbers beside it:
a law without a floor, a formula outside the range it was made for, packages that lack one line, an end that no real board reaches.

## 1. Comparisons

### 1.1 A ceramic capacitor and a live cable

- **Sources.** Texas Instruments SLLY019, March 2016, https://www.ti.com/lit/pdf/slly019, oscilloscope pictures: 18 V, 1 m of
  AWG 18, some 1.5 µH; 1 µF X7R for 50 V rings to 56.31 V, one for 100 V to 32.67 V. Linear Technology AN88,
  https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf: 24 V, 1 µH: 57.2 V with 10 µF, 41 V with
  22 µF. Neither states case size, part number or spread.
- **Judges** the law of `capacitor` (`crates/nihilo-native/rt/analog.md:16-24`), `half` in `registry/passive/capacitors.csv`,
  `registry/world/bench-supply`; on the power branch the attack "plugged in under voltage".
- **Ours.** `world/bench-supply` with `Cap(1uF, volts: 50V)`, a 0603 of X5R: 18.0 V, the cable has no inductance. With 1.5 µH: 250.8 V. The case of
  AN88 with our 10 µF for 50 V: 544 V against 57 measured; the maker's curve of that part gives 93 V [C].
- **Why.** Our capacitance falls as 1/v² without end; a real one keeps some 5 %. The curves that the maker shows on the pages
  named in `capacitors.csv` agree with ours up to `half`. Beyond, 10 µF for 50 V has 28, 12 and 5 % left at 12, 24 and 50 V;
  ours has 25, 8 and 2 %. For parts of X5R ours has 0.32 to 0.69 of the maker's capacitance at the rating.
- **Checked** [C] with the resistance that makes the 100 V part ring as measured (0.22 Ω): with the maker's curves the two parts
  that we could have there ring to 37 V (0805 X7R) and 70 V (0603 X5R), which has the measured 56 V between them; with our law
  to 38 and 232 V; with a floor of 4 % to 38 and 69 V.
- **What the attack says** [C], 1 µH, 0.06 Ω, 1 µF beside the 10 µF, our law against the maker's curves: 5 V, 25 V part: 12.8
  and 12.4 V. 12 V, the same: 108 and 47 V. 24 V, 50 V part: 818 and 101 V. Right for USB, absurd for machines.
- **To change:** a floor `k`. `C = farads (k + (1-k)/(1 + (v/half)²))`, `q = farads (k v + (1-k) half atan(v/half))`. Our fits from
  0 V to the rating against the maker's curves, `half` now → then, `k`, largest error in points now → then [C]:

      CL10A105KB8NNN  1uF   50V  7.15 →  6.85  0.045   4.1 → 1.4  |  CL21A226KPCLRN  22uF  10V  3.25 →  2.95  0.070  4.0 → 1.5
      CL10A225KA8NNN  2.2uF 25V  4.80 →  4.45  0.055   4.3 → 1.6  |  CL21A226MAQNNN  22uF  25V  5.00 →  4.70  0.050  3.8 → 3.2
      CL10A225KB8NNN  2.2uF 50V  6.65 →  6.45  0.050   5.1 → 2.4  |  CL21A226MAYNNN  22uF  25V  4.50 →  4.25  0.050  4.6 → 2.6
      CL10A225KO8NNN  2.2uF 16V  4.50 →  4.10  0.065   4.5 → 1.4  |  CL21A226MOQNNN  22uF  16V  3.85 →  3.60  0.050  3.8 → 3.2
      CL10B104KB8NNN  100nF 50V  47.6 →  40.1  0      10.0 → 1.8  |  CL21A475KAQNNN  4.7uF 25V  7.55 →  7.10  0.055  3.8 → 2.0
      CL10B105KA8NNN  1uF   25V  11.25 → 10.35 0.088   1.0 → 0.9  |  CL21A475KBQNNN  4.7uF 50V  7.55 →  7.25  0.042  3.8 → 1.8
      CL10B225KP8NNN  2.2uF 10V  8.50 →  8.45  0.002   1.1 → 1.1  |  CL21B105KBFNNN  1uF   50V  28.95 → 29.65 0.042  4.2 → 1.4
      CL21A106KAYNNN  10uF  25V  5.10 →  4.80  0.045   3.8 → 1.4  |  CL21A225KBQNNN  2.2uF 50V  14.35 → 13.40 0.062  4.8 → 4.9
      CL21A106KBYQNN  10uF  50V  7.00 →  6.75  0.045   4.2 → 1.7

- **Not proved:** anything above the rating (extrapolated, and a dielectric that breaks down is in no model); spread, ageing,
  temperature. The curves are the maker's own. For a ripple of 0.1 V and less the same pages show 5 to 32 % less than nominal.

### 1.2 One via, and wide tracks

- **Source.** Brooks and Adam, PCD&F, February 2016, https://pcdandf.com/pcdesign/index.php/magazine/10604thermal-modeling1602:
  tracks 15 cm long that change sides through one via of 10 mil, FR-4 of 1.5 mm, still air, thermocouple, 6 minutes; the board
  was cut and the copper measured (2.1 mil above, 2.9 below, 2.05 ordered). The room is not stated, 25 °C taken.
- **Judges** `via_warmth` and `track_rise` in `crates/nihilo-physics/src/judge.rs:264-304`, on the power branch also `demands`.

| track, current | measured: track, via, °C | rule of P003 for the via | our solved board, copper as cut |
|---|---|---|---|
| 0.69 mm, 4.75 A | 66, 64.5 | 209 | 66, 73 |
| 0.69 mm, 6.65 A | 114, 109 | 421 | 114, 130 |
| 5.1 mm, 4.75 A | 30.5, 31.5 | 209 | 30, 32 |
| 5.1 mm, 8.55 A | 40.5, 44.5 | 726 | 41, 49 |

- The solver has the tracks within 1 K and the via 1 to 20 K too warm (our wall is 18 µm). The rule beside it, a track of the
  via's section, warns from 1.3 A and calls 2.1 A an error; a hole of 0.3 mm: 1.5 and 2.4 A. The via is as warm as its tracks.
- For wide tracks the same formula errs to the other side: 5.1 mm here 1.7 and 6.4 K against 5.5 and 15.5 measured. For those
  of 1.7: 2.5 mm with 5 A 12 K against 8 to 9.5; 5 mm with 10 A 18 against 10 to 20; 44 mm with 50 A 20 against 21.
- **To change:** where a board is solved, P003 takes the solved temperature. **Not proved:** rows of vias, planes, other holes.

### 1.3 A track until it melts

- **Source.** Brooks and Adam, https://www.signalintegrityjournal.com/articles/1704-how-do-traces-fuse-melt: 15 mil of half an
  ounce at 6 A melts after 2.75 s. A wider one (20 mil, 1.5 oz) stays at 213 °C for two hours with 8.3 A; with 8.5 A the board
  chars for half an hour, and from some 514 °C on it runs away.
- **Judges** `pulse::Strip::lasts` with `MELTS_C` (`crates/nihilo-physics/src/pulse.rs:14, 38`), and on the power branch P003,
  "melts after ... s" (`judge.rs:447`).
- **Ours.** `Strip{0.381, 17.5, 1.6}`, 6 A, from 22 °C: 300 °C after 1.0 s, 470 °C after 2.75 s, 1085 °C after 12.4 s. With 25 µm of
  copper 62 s. Without any loss 0.10 s. The wider track at 8.3 A comes to rest at 275 to 340 °C, depending on the board, whose
  size and laminate are not stated.
- Laminate decomposes from some 300 °C on [E]; copper without its board is gone 0.05 s later [C]. **To change:** end where the
  laminate does, and say that the track burns off, not that it melts. **Not proved:** one track, one current.

### 1.4 Regulators and transistors with a tab

- **Sources.** AMS1117: table 1 of the maker's datasheet, http://www.advanced-monolithic.com/pdf/ds1117.pdf, six boards of 1.6 mm with
  1 oz. TO-252: ROHM 64AN140E, April 2022,
  https://fscdn.rohm.com/en/products/databook/applinote/ic/power/linear_regulator/to252_thermal_resistance_information_an-e.pdf:
  boards of 76.2 x 114.3 mm, 70 µm of finished copper, every dimension stated or drawn, still air after JESD51-2A; read out
  of the vector drawing at the areas of which it shows a board. That each point was measured is not said in so many words.
- **Judges** `R = 0.6 theta-ja` (docs/PHYSICS.md:49-73), `registry/power/ams1117/package.nhl:25, 53`, `lm317:21`, `l78m05:20`, the solver.
- **AMS1117**, copper on top, below, board in mm²: 2500/2500/2500: 55 measured, 86 ours; 1000/2500/2500: 55, 88; 225/2500/2500: 65, 100;
  100/2500/2500: 80, 117; 1000/1000/1000: 60, 101; 1000/0/1000: 65, 102. The same page states 15 °C/W from junction to tab. With
  `theta-jb 15C/W` ours are 47, 49, 60, 78, 62, 63 (−14 to +3 %); on the power branch, where that heat leaves through the tab
  alone, 58, 60, 72, 92, 73, 75 (+6 to +22 %).
- **TO-252** at 1 W. The share inside is taken as 3 K/W: the note's own curve stands at 3.7 to 5 K/W after 10 to 100 ms.

| boards | measured, K/W | ours with 3 K/W | power branch |
|---|---|---|---|
| copper on top, 49, 300, 600, 1200 mm² | 131, 62, 47, 35 | 107, 59, 46, 37 | 133, 62, 47, 37 |
| land of 49 mm² on 36 vias, below 100, 600, 1200, 5505 | 91, 53, 43, 30 | 89, 50, 39, 27 | 99, 51, 39, 28 |
| both sides, 49, 300, 600, 1200 | 97, 51, 40, 31 | 99, 53, 39, 29 | 117, 54, 39, 29 |
| 1200 mm² below, 0, 1, 2, 4, 9, 25, 36 vias | 71, 68, 62, 57, 50, 44, 43 | 70, 65, 61, 56, 49, 40, 39 | 85, 76, 70, 62, 52, 41, 39 |

- Mean −4 %, −18 to +5 % (at a rise of 100 K −9 %, −17 to +2 %); power branch +3 %, −8 to +20 % (−2 %, −19 to +22 %);
  5 and 7 % off on average. The quarter of docs/PHYSICS.md holds in both. With what our two packages of this size have, `theta-ja 100C/W` alone: +110 %, +31 to +180 %. No package states
  `theta-jb`, here or on the branches with new parts; more than forty parts have a tab or a die pad. **Not proved:** other cases, other dies.

### 1.5 The same boards while they warm up

- **Judges** `heat_after` and `endurance` of the power branch ("too hot after ... s"). Single pulses of ROHM's section 4 [R], K for 1 W,
  measured / ours with 3 K/W inside:

| board | 1 s | 3 s | 10 s | 30 s | 100 s | 300 s |
|---|---|---|---|---|---|---|
| 49 mm² | 11 / 22 | 18 / 38 | 33 / 60 | 58 / 89 | 98 / 120 | 125 / 131 |
| 300 mm² | 8.4 / 9.2 | 11 / 13 | 17 / 19 | 26 / 31 | 43 / 50 | 57 / 61 |
| 1200 mm² | 7.9 / 8.9 | 10 / 11 | 14 / 14 | 19 / 19 | 26 / 28 | 33 / 35 |
| 49 mm² on vias, 5505 below | 7.5 / 11 | 10 / 14 | 14 / 17 | 18 / 20 | 23 / 23 | 27 / 27 |

- What ours says for 30 s the real one reaches after 30 to 45 s with some copper around it, on a bare land after 80 s: the body
  stores heat, ours stores none. The branch says so, and it is the safe side.

### 1.6 SOT-223 on a large board

- **Sources.** LM1117, SNOS412, table 9-2, https://www.ti.com/lit/ds/symlink/lm1117.pdf, and AN-1028, https://www.ti.com/lit/pdf/snva036: sixteen
  layouts on one board of 4.5 x 5 inches, a regulator on 1 oz and a transistor on 2 oz [R], junction by the voltage of a diode.
- **Ours**, the whole board as drawn, 1 W: regulator with 15 K/W inside +4 to +47 %, mean +17 %; transistor with 12 K/W +41 to +69 %, mean
  +55 % (one square inch on top: 39 K/W measured, 65 ours). 27 µm of plating more takes some 8 and 5 points off. With today's rule the
  regulator is +66 % on average. Power, vias and wires to the heated place are not stated, and the two series differ by more than
  doubled copper does in our model. 1.4 speaks for the solver. Too hot, but beyond the quarter that we claim.

### 1.7 How thick copper is

- **Source.** Texas Instruments SBOA533A, https://www.ti.com/lit/pdf/sboa533: tracks of 3 inches ordered with 1 oz, cut, under an electron
  microscope, 4-wire resistance. 2.5 mm wide: 62 to 64 µm; 5 mm: 61 to 62; 44 mm: 42. Resistance measured, ours as ordered, ours with
  the true section: 8.0 to 8.7, 15.0, 8.4 mΩ; 4.6 to 4.8, 7.5, 4.5; 0.77 to 0.80, 0.86, 0.72.
- Lone narrow tracks are plated up to 1.8 times as thick (in 1.2, cut as well, up to 1.4). docs/PHYSICS.md:269, 276-278 says the
  opposite: true losses 10 to 20 % larger. Heat and voltage lost err to the safe side; a track used as a shunt or a fuse is off by
  nearly two. **Not proved:** the factory we order from, dense boards, layers inside (no plating there).

### 1.8 Whole arms

- **Sources.** Recordings by users of LeRobot of nine SO-101 arms, Hugging Face, mostly Apache-2.0: youliangtan/so101-table-cleanup,
  aaronsu11/so101_fruit, nikodembartnik/so101_pencil_holder_2, Trelis/SO-101-ACT, RebelDot/single_so101_cubes,
  lsalomme/so101-d1v2-cube-pick-place, yuk6ra/so101-onetape-cleanup, RoboColosseum/so101-upright-bottle, IlyaGusev/so101_pick_gum. Goal and
  angle of six joints, some 30 times a second; 88 episodes, 20 minutes. Voltage and load are not stated; LeRobot writes P = 16 and 254 into
  the registers of acceleration.
- **Judges** `registry/servo/sts3215` (`loss`, motor, registers) on our own SO-101 bodies, all six joints coupled.
- Mean distance to the real angle in degrees, pan, lift, elbow, wrist, roll: model of 12 V 0.37, 0.97, 0.93, 0.43, 0.43 (worst arm 0.84, 2.10, 1.98,
  0.63, 0.86); 7.4 V 0.44, 1.26, 1.11, 0.44, 0.55; the servo of 7.4 V at 5 V 0.42, 2.22, 2.06, 0.60, 0.61. The goal itself is 1.4 to 4.7° away.
- Lag 127 to 140 ms, ours 136 to 147. Lift and elbow hang 1.2 and 2.2° below the goal, ours 1.0 and 2.0 with `loss` 52.3 %, 0.9 and 1.6 with
  30 %: under an arm's load the package's number is the better one. With 50 in register 85 ours would lag 173 to 210 ms.
- Seven arms fit 12 V clearly, one hardly, one (so101-onetape-cleanup) fits 5 V. Either those are 12 V arms, or our servo at 5 V is too weak: whoever builds an SO-101 from the
  usual list has 7.4 V servos on 5 V. **Not proved:** torque limit, current, heat, any known load.

### 1.9 A printed cycloidal gear

- **Source.** arXiv 2504.17249, figure 8 [R], https://arxiv.org/abs/2504.17249: power out over commanded torque times speed, so drag of the motor is in it.
- **Judges** `efficiency 0.9` of `registry/gear/reducer` (branch `claude/nihilo-joint`). 3 to 14 Nm: 0.79 to 0.98. 1 Nm: 0.5 to 0.79; 0.6 Nm: 0.14 to 0.32.
  At 5 rad/s 20 Nm: 0.63, and the smaller actuator from 0.85 at 6 Nm to 0.36 at 11 Nm. A friction of some 0.3 Nm at the output
  beside the factor would explain the low end [E].

## 2. Found, not compared

- **Recordings of a 12 V STS3215**, linked in BAM's `docs/usage/actuators.rst` (https://github.com/Rhoban/bam, Apache-2.0): release `sts3215-12v-bam-data-v1`
  of T-K-233/bam. Not read yet. They would settle 1.8. The same page
  states what the factory writes: register 41 = 0, 85 = 50, 86 = 1; one unit is 100 steps/s². `sts.h:176` has 254.
- BAM's recordings of XL330, MX-64, MX-106 and Waveshare ST3025 (same page): for servos that we do not have yet.
- Cells: Sandia's 18650 database, https://www.osti.gov/biblio/1421622 [S]; impedance of 21700 cells, https://zenodo.org/records/15422339 [S]. No model yet.
- Two steppers on a dynamometer, https://gitlab.cba.mit.edu/davepreiss/motor-testing-data, no licence: for a model of a stepper's torque.
- mjbots states 84 to 95 % and 0.20 to 0.40 W at rest for two controllers at 24 and 36 V, 15 to 50 kHz,
  https://blog-575.pages.dev/2022/05/11/moteus-r4-11; no current, no transistor named: nothing to compare with.
- WS2812B: 52.5 mA at most and just under 1 mA dark, https://www.pjrc.com/how-much-current-do-ws2812-neopixel-leds-really-use; ours
  36 mA and 1 µA after the V6 datasheet (`registry/led/ws2812b/pixel.c:27-28`): older revisions drain a battery that ours spares.
- CH32V003 in standby: 9 to 10.5 µA [S], ours 7.6 to 9.1.

## 3. Looked for and not found

Resistance or heat of an XT60 or XT30 by anybody but shops; an STS3215 on a dynamometer; how long reading six servos takes; noise and
linearity of the G431's converters; cogging of the mj5208; friction of a printed cycloid without load; the true thickness of copper from
JLCPCB (its own pages say 35, 41 and, once and without a method, 50 µm); curves of our capacitors by anybody but their maker.

## 4. Worth more time, in this order

1. The 12 V recordings of 2, and an arm whose voltage is known.
2. Overshoot at the switching node: measured inductances of published layouts against `hotloop.rs` and P009, which only closed forms have judged.
3. The transistor of 1.6, and measured losses of a half bridge whose transistors and current are named, against `losses.rs`.
