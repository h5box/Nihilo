# What is worth doing next

In the order of what it is worth to somebody who wants to build an arm, and later a humanoid. The goals of the week and who does what stand in
[README.md](README.md), what is written already and waits in [first-train.md](first-train.md), the smaller faults in [findings.md](findings.md). In brackets: where the proof is, or how to see it. `OLD/x` is a
page of 25 December 2026: `git show 7db70a378:plan/x`. Look first whether a line still holds, and take it out in the commit that settles it.

## 1. What only a real part can say

1. An RP2040 answers `examples/truth`: a small board with one is at hand since 26 December, and no Arm chip has been asked yet. It tells the cycles of the
   Cortex-M0+, the core of our STM32G031 too, and how the blocks behave that the RP2350 has as well: UART, SPI, I2C, PIO, PWM, DMA, USB. The program runs from RAM,
   so what the board holds stays, and then shows itself as a small drive with its answers in a text file: whoever has the board needs no program and no wire.
   The RP2040 becomes a package on the way.
2. An STM32G431 answers it. All joints run on it, and no STM32 has run a line of ours. [docs/TRUTH.md: the ESP32-C3 showed a driver that lost data]
3. Without buying anything: published recordings of an STS3215 for 12 V, turned into the table that `nihilo fit` reads; and the nine SO-101 arms again, since the
   friction of our servo was changed after the first time. [docs/TRUTH.md, "What others measured"; OLD/facts/measured.md, 1.8 and 2]
4. One `examples/joint24`, clamped, without a gear, on a supply with a limit. Probes first at GLx and SPx, at 20 A: whether a gate rises while its neighbour
   switches, only a board says. Two motor wires that touch carry 460 to 1100 A until the driver opens after 4 us, and the transistors bear 400: by hand.
   [docs/JOINT.md; OLD/reviews/boards.md, 7]
5. A printed cycloid with a small load: at 0.6 Nm 14 to 32 % were measured, ours passes on 62 %. [registry/gear/reducer/package.nhl]

## 2. An arm that hurts nobody

1. **A brake that holds.** Relays short the motors of the arm since 25 December: from stretched out level the hand comes down with 0.25 to 0.6 m/s and not with
   2.4. Still open: `check` says J024 of the stop where it said J021 before ([stop/left.md](stop/left.md), at its end), one solder bridge at `COIL_END` takes the
   brake of a joint away, and nothing holds the arm where it is.
2. **The wrist after the button.** The capacitors of the joints feed its 12 V on. The hub alone is below 4 V after 0.3 s; for the whole arm nobody has
   computed it, and two circuits that were tried for it do not pass `check`. After any change of the hub's circuit ask the whole arm again: `nihilo -C
   examples/arm6 check`, six minutes, no J020. [`expect volts hub/VSERVO ..4V` in the scenario `stop`; [stop/left.md](stop/left.md), at its end]
3. **A second contact in the button, read by the hub.** Two wires of its cable that touch stop nothing, and nobody notices. [examples/arm6/hub/README.md, "What
   still goes wrong"]
4. **The place after power-up.** Joints forget it, and somebody has to lift the arm into a pose that is known to 12 degrees. With a humanoid nobody can. A
   second encoder behind the gear would know it. [examples/arm6/hub/README.md, "Starting and stopping", 7]
5. **How exact the hand is.** The play of the gears, 0.5 degrees in each drive, and their give stand in no number of `sim` and `motion`.
   [examples/arm6/README.md, "What is not modelled"]
6. **A rod to the elbow.** Of the 2.9 Nm that hold the arm stretched out 2.1 are the link with the elbow's drive. With that drive at the shoulder the same motors
   hold about 0.5 kg for long, not 0.03: by hand. It takes a closed chain of links. [`nihilo -C examples/arm6 motion`; docs/LIMITS.md, "What a source cannot say"]

## 3. From an arm to something that walks

1. **Something that walks here.** A machine may stand on the ground now: `loose`, `ground`, `pad` in [docs/LANGUAGE.md](../docs/LANGUAGE.md). Nothing with legs has
   walked in `sim` yet with its motors and its board: the bodies of `examples/walker` live in MuJoCo, and only board and servos here, at 0.3 times real time. The
   first small step is a car: two wheels, a gyroscope, a table with an edge. [examples/walker/README.md; OLD/reviews/blind/README.md, 109]
   After a board that lets a robot of 40 cm walk come a servo of 20 g instead of one of 55 g, sensors of distance and a camera's socket, a gait that was
   learned from outside and feels what the sensors feel. Its shells come from outside: [duck/README.md](duck/README.md), goal 4 of this week.
2. **Speed.** A second of the arm takes some 100 s of one core, so nobody has played ten minutes of work, in which motors get warm. Units take steps
   of their own length, also behind the switch of a stop, and no single cluster is half of the work any more. `nihilo fit` finds a joint without circuit and firmware
   (`nh_reduced`), and no machine can be played with such joints yet. [`nihilo -C examples/arm6 sim move`; docs/ARCHITECTURE.md, `reduced`]
3. **More joints.** `joint-group` takes eight, and one bus reaches eight 700 times a second at 80 % load. A humanoid needs several buses that keep one time.
   [registry/firmware/joint-group/joint_group.h; docs/JOINT.md]
4. **The machine as a whole**: `safety`, cost, the current of its supply, tolerances, shorts between wires, a joint that somebody throws. [docs/LIMITS.md, "Machines"]
5. **The main computer.** The lines for Linux in `examples/brain` have run on no module. [its README, "What nobody has checked"]
6. **Two grounds**, for buses on long cables. It touches every crate. [OLD/later.md, 12]

## 4. The search behind an emergency stop

1. J021 means that no way past the button was found. Readers fooled it more than forty times. `plan/stop/tools/judge.sh PROGRAM REGISTRY`, 17 minutes, asks it about 84
   machines by hand and random ones: no false J021 may come. [stop/README.md](stop/README.md)
2. Right machines that it still refuses, and why. [stop/left.md](stop/left.md)
3. A button that opens lets a line rise through its pull-up, and an inverter takes the gate away: a common drawing, for a cut wire stops as well, and right, but
   J020 refuses it. With a buffer and a line that falls it gets J021. [`stop/cases/right-line-that-rises`]
4. Of the 84 machines 42 are in no test of cargo. They belong into `crates/nihilo-check/tests/stop-cases`, and the judge into `tools/`, before this directory goes.

## 5. Boards, chips, parts

1. Firmware of others that stops at its start, by the names of the registers. [docs/LIMITS.md, "Firmware and chips"]
2. Limits above 1 V that count from another pin than ground stand in the packages now (`over-supply`), but S003 does not judge them: 13 V at a BOOT
   that bears 8 V is green. The runtime measures them. [docs/LIMITS.md, "Power"; crates/nihilo-native/src/judge.rs, `overloads`]
3. moteus c1, a motor controller of others, as a measure for the placer: complete with our places after 981 s, with one seed. [OLD/repro/moteus-c1/README.md]
4. A new exam: fresh devices with one mistake each, by somebody who has not read the rules. The three old ones say little now, for most of what they let through is
   repaired. [OLD/exam.md]
5. Of the rows in OLD/reviews/blind/README.md that are not struck out 109, see above, and 183 are open: a diode with a small `n` and without `tc_v` in a package
   of one's own blocks nothing when it is warm. 108, 151 and 178 nobody has looked at again.
