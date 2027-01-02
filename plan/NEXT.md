# What is worth doing next

In the order of what it is worth to somebody who wants to build an arm, and later a humanoid. The goals of the week and who does what stand in
[README.md](README.md), the smaller faults in [findings.md](findings.md). In brackets: where the proof is, or how to see it. `OLD/x` is a
page of 25 December 2026: `git show 7db70a378:plan/x`. Look first whether a line still holds, and take it out in the commit that settles it.

## 0. What the pause from 29 December to 1 January left

Work goes on since 1 January 2027, 12:14 UTC, and on 4 January a first preview goes out: [preview.md](preview.md) comes before this page. `main` was b8f903047 in between; each day every test was green on Linux, and the Mac red for a fault of ours, repaired in 476478138. What lay on the branches of the five then, and in which order it is taken up:

1. **Simulation, `claude/nihilo-power-physics` at b318f02b8** (by content, never the branch whole): monitors that read to one digit (200afe8c6, 7387cb951); the report of the red team names
   what the device said (d5bd6824d, 65da9b875); a regulator that is off gives nothing, now in the small form only: b3971b3ab needs f6e33c42a, which c3d611434 took out of the main line.
   Then b318f02b8, which has no test of its own yet: **a switch for a fault in a supply pin made a board a hundred times slower**, because the net behind it had no capacitance, was
   taken for a signal and drew the bus into the circuit of the supply. Seven faults of `arm-driver` were never decided for that (H008). Measure `faults 'monitor.VBUS open'` before and after.
2. **Boards that were refused, with the reason; none of them is to be ordered.** `blower/drive`: with every piece at its low end it does not see within 0.3 s that a wind drives the wheel too
   fast (`blown`), and `falls-silent` lets the pack's line reach 13.6 V of 13.5; it has no `safety` line. A crash of the simulation in `power-loss pack at rest until VBAT is at 3.32V` did not come
   again with three scenarios; the whole board has to say so. `blind/roof-window/window`: a wire of the motor's plug that slips to 5 V or 3.3 V gives 1.8 V at ISEN, which bears 1 V, and
   2.6 W in the sense resistors. `brain`: the stop
   that one bridge of solder held open has a second way now, by a second pair of contacts, and 94 faults around it are played (its README); the whole `fab` has to say so.
   `arm6/hub`: the two lines of its USB are of unequal length, a servo's plug on
   ground takes 3.3 A from a converter for 3 A, and two wires of its stop that touch hold it open.
3. **What GitHub worked on meanwhile** (`device.yml`; what the runs leave is kept 14 and 30 days): the faults of `arm-driver` in three shares, then its whole `fab` with `from` = the three;
   `blower/grip`; `blocks/wheel`; `turtle-car/walks`. On the branch of worker 3:
   `duck/board`, which has passed (`results/m-duck.txt`).
4. **Passed whole:** `busbars/reader` (4dccc5d7e: 3 scenarios, 12 promises, 181 attacks, 79 dollars for one), `blocks/two-supplies`, with which `higher-of-two` is no draft any more; `blind/roof-window/wall`; `blind/window-reminder`.
5. **Speed.** A run of CI with all answers there took 43 minutes, one after a change of the simulator's core 70. The first run after the pause that changes nothing in the core shows what the
   kept answers of the packages save. Next: [speed](reviews/speed.md), "Where to go on", at its end.
   The small form of `hand-warmer` (`touch`, 19 to 23 times the clock instead of 28 to 30) and of `busbar-thermometer` (`hot`, 4 instead of 5) has become slower since 8c3d749f5 of 29 December,
   measured in turn on one idle machine; nobody has looked for the change that did it.
6. **Parts.** The round of 1 January agreed on 1078 parts, and 73 new packages came of it. 257 more lack some three numbers each: [reading/gaps.csv](reading/gaps.csv) asks two readers for them. 153 wait for a
   program that writes their family.
7. A bench test of the H-bridge once "did not come to an end" on a worker (`half-the-pulses`) and never again; the cause is not known.
   The duck that fell when it was asked for 0.15 m/s is no fault of a commit: it is at its edge there, in the program of 26 December as well, and the 0.83 m had been MuJoCo's
   ([examples/duck](../examples/duck/README.md)). Why it leaned 16° here and 11° there was the battery, which its program now reckons with: 13°. Open: the other 2°, and how seldom it falls now.
8. **A real board** (RP2040, then a ring of eight lamps, then the servo) is only asked for when the four systems are green, and nothing is connected before the person has agreed.
9. **The four systems.** On 29 December Windows and both kinds of Linux are green, the gripper on Windows too; GitHub had no Mac. The same files come out on all three, but for two reports:
   `sim` of the skeleton says how fast it ran (`pace`), and `fab --draft` of `blower/grip` on Windows left out how much of the firmware was played "since it takes long". So a clock decides what
   a report holds: the first belongs out of the comparison or out of the file, the second has to be decided by counting.
10. **Chips and firmware, as they were left in the evening of 1 January.** Not begun, in this order: what `crates/nihilo-native/rt/nh_model.h` has to say of what the batch of power-physics brings, once that is in
   the main line; the whole `fab` of `brain` with its 111 parts, where the test at the factory is counted again (its README has the list); programs for a real STM32F103 and STM32G431 beyond the two of
   `examples/truth`, only once the person has agreed, and the F103 last. `nihilo compare`: an order and its end between the same two rows of a board leave no trace in its `lit`, and nothing says so.
   The three rows under "chips" in [findings.md](findings.md).

## 1. What only a real part can say

1. An RP2040 has answered on 26 December, from its RAM: cycles of the Cortex-M0+, the core of our STM32G031 too, its blocks, its drivers, its open pins and what it draws,
   and ours has taken it over ([docs/TRUTH.md](../docs/TRUTH.md)). Not asked yet: a program in its flash, anything with something at the pins, and the second core.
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
3. **A contact of the button that has failed, told by the hub.** Each of the two ends the line by itself since 1 January 2027, and nobody notices when one no longer does. [examples/arm6/hub/README.md,
   "The board"]
4. **The place after power-up.** Joints forget it, and somebody has to lift the arm into a pose that is known to 12 degrees. With a humanoid nobody can. A
   second encoder behind the gear would know it. [examples/arm6/hub/README.md, "Starting and stopping", 7]
   Done: `turns` in a joint (docs/LANGUAGE.md), and the firmware with its tests (docs/JOINT.md, fault 16; a driver for the MT6701). The plug on `joint24`, with the scenario
   `turned-while-off`, and the encoder's own board, `examples/joint24/behind`. Left: `arm6` with it, and the sentences about 12
   degrees. Its joints have no place for a magnet on the axis: the output face of the gear is screwed to the next link. So it takes a hollow shaft
   through the gear, or a ring of magnets around it, and links drawn anew.
5. **How exact the hand is.** The play of the gears, 0.5 degrees in each drive, and their give stand in no number of `sim` and `motion`.
   [examples/arm6/README.md, "What is not modelled"]
6. **A rod to the elbow.** Of the 2.9 Nm that hold the arm stretched out 2.1 are the link with the elbow's drive. With that drive at the shoulder the same motors
   hold about 0.5 kg for long, not 0.03: by hand. It takes a closed chain of links. [`nihilo -C examples/arm6 motion`; docs/LIMITS.md, "What a source cannot say"]
7. **What the whole run of `examples/arm-driver` left open.** It went to its end on 27 December: 28 scenarios, 75 promises, 572 attacks. Four more attacks are judged by no
   scenario, two faults of its microcontroller's clock were not played, and the test of the finished board finds 56 % of the mistakes. [docs/STATUS.md]

## 3. From an arm to something that walks

1. **More that walks here.** `examples/duck` walks since 26 December with bodies, ground, servos, board and firmware in one simulation, in its shells and by what its own
   sensor feels: a minute ahead, turns both ways, and with the worst sensor its maker allows. A second of it takes some fifteen seconds, and a push and a floor that is not level are still to be
   played. Let go while it stands it falls on its bill, so its program lies down first; how stiff the gear of its servo is, which says how hard that is for the teeth, somebody has to measure. After it come a servo of 20 g instead of one of 55 g, sensors of distance and a camera's socket, and a gait that was
   learned with these legs. [examples/duck/README.md]
2. **Speed.** A second of the arm takes some 130 s of one core, so nobody has played ten minutes of work, in which motors get warm. Units take steps
   of their own length, also behind the switch of a stop, and no single cluster is half of the work any more. `nihilo view --page` moves a machine with joints of a few numbers
   (`nh_reduced`), and `nihilo sim` has the hardest seconds of a large one judged by the full joint, and whoever leads them played against joints of a few numbers. [`nihilo -C examples/arm6 sim move`; docs/ARCHITECTURE.md, `reduced`]
3. **More joints.** `firmware/joint-buses` leads 32 on four buses of two chips by one beat, against joints played by a model; two whole joints with motors do it in
   `examples/joint24/pair`. Open: the same with 32 whole boards, with crystals and motors that differ, and on real chips. [docs/JOINT.md, "More joints than one bus can bear"]
4. **The machine as a whole**: `safety`, cost, the current of its supply, tolerances, shorts between wires, a joint that somebody throws. [docs/LIMITS.md, "Machines"]
5. **The main computer.** The lines for Linux in `examples/brain` have run on no module. [its README, "What nobody has checked"]
6. **Two grounds**, for buses on long cables. It touches every crate. [OLD/later.md, 12]

7. **The world of a robot's brain**, where the work of 1 January stopped. Pictures have noise and exposure; blur, lamps that flicker, light from a side and a camera that hangs a little crooked are not begun
   (docs/LIMITS.md, "What a camera sees"). `examples/so101` is led by LeRobot as it is, in ten runs: play it some hundred times at random places, as `examples/fetch/trials.py` does, and let LeRobot record
   and learn. By the clock it needs a computer that does nothing else. Linux on `examples/brain` and a learned gait are not begun.
8. **`arm-driver` and a gripper that squeezes.** Found on 1 January: LeRobot lets the servo of the gripper report too much current from 1.6 A, and the guard made it weaker only from 2.0 A, which a jaw 14 degrees
   too far in a block does not reach. It now does from 1.5 A (`GRIP_MA` in `fw/guard.h`, `a_gripper_that_lerobot_has_set` in `crates/nihilo-native/tests/servo/guard.c`). Open: let LeRobot itself squeeze in
   `examples/so101` once more. [examples/so101/README.md, "What to know"]

## 4. The search behind an emergency stop

1. J021 means that no way past the button was found. Readers fooled it more than forty times. `plan/stop/tools/judge.sh PROGRAM REGISTRY`, 17 minutes, asks it about 84
   machines by hand and random ones: no false J021 may come. [stop/README.md](stop/README.md)
2. Right machines that it still refuses, and why. [stop/left.md](stop/left.md)
3. A button that opens lets a line rise through its pull-up, and an inverter takes the gate away: a common drawing, for a cut wire stops as well, and right, but
   J020 refuses it. With a buffer and a line that falls it gets J021. [`stop/cases/right-line-that-rises`]
4. Of the 84 machines 42 are in no test of cargo. They belong into `crates/nihilo-check/tests/stop-cases`, and the judge into `tools/`, before this directory goes.

## 5. Boards, chips, parts

1. Firmware of others that stops at its start, by the names of the registers. [docs/LIMITS.md, "Firmware and chips"] A joint with an AT32M416, whose package is there since
   27 December (docs/JOINT.md, "On a chip with 16 KiB of RAM"): the firmware of `examples/joint24` takes 16.6 KiB of RAM without its stack, 11 of them the code of the current loop, and that chip has 16; from its flash,
   five wait states at 180 MHz, nobody has run the loop.
2. A new exam: fresh devices with one mistake each, by somebody who has not read the rules. The three old ones say little now, for most of what they let through is
   repaired. One is being written since 26 December. [OLD/exam.md]
3. Of the rows in OLD/reviews/blind/README.md that are not struck out 109, see above, and 183 are open: a diode with a small `n` and without `tc_v` in a package
   of one's own blocks nothing when it is warm. 108, 151 and 178 nobody has looked at again.
4. **What thick copper costs.** A board with 70 um is told to be unlike what was quoted, and has no price of its own. On 28 December 2026 neither JLCPCB's guide to copper weights nor
   JLC's price notices named one: "Always refer to the actual online order page". It needs a quotation with its date.
5. **The page on real phones and graphics cards.** The pace is measured in a browser that draws by the processor. Nobody has held it against a phone or a card yet.
6. **Creepage and isolation barriers.** The layout keeps the clearance that the voltages ask for, and nothing keeps a strip free across the whole board between mains, or a battery of many
   cells, and what a hand touches: nothing cuts a slot for it, no rule lets a part stand astride. The first large thing for boards after the preview release.
7. **Time for boards.** Placing takes most of it, and a small change of the source lays the whole board anew: tracks that the change does not touch could stay. `fab` lays a board out twice where
   its texts find no room. On `examples/joint24` choosing the vias takes 29 s alone. When only faults remain and no connection is missing, no other placement is tried.
   **The board of `examples/joint24` takes 66 minutes in the tests and took 13** (`joint::is_routed_and_kicad_has_nothing_against_it`, 1 January 2027). The program is not slower: with the
   circuit of 01cd6d930, before the plug of the encoder behind the gear, the code of b7515d497 passes that test in 538 s. With today's circuit and the 10 A of its source the best first
   board has all connections, and VBUS gets 38 K warmer than the board at (47.5, 48.3) in layer 3, where 30 K are allowed. Laying its tracks anew (`layout/cool.rs`, four attempts, 320 s) makes it
   worse, for each attempt starts from nothing. Then come up to three times four other arrangements (`COOLER` in `layout.rs`), each with the same cure. In the first of these the best one lacked a
   connection and was still cooled, more than three rounds of 320 to 370 s, though a board that lacks one cannot win over one that lacks none. What to do, shortest first:
   - Done on 2 January: in the loop over `COOLER` an arrangement is cooled only if `score.unrouted == 0`. With the circuit of 1 January that test takes 26 minutes with it. All 41 boards of the
     examples were laid out as `fab --effort 4` does (`stages/boards.rs`) before it; three came into that loop, `two-supplies`, `knob` and `joint24`, and all three are the same to the last digit after it.
   - Done on 2 January in the source of joint24: the relays turned about, for phase V went round half of the board to reach them, and the crowded parts given their places. Of twelve
     arrangements ten have no two parts in one where two had, and with the currents of the scenarios no copper gets 30 K warmer than the board (with all that `amps` allows, VBUS does, by 31 K: F029). The layout of `fab` took 12 minutes here with `--effort 1`.
   - The real cure: take out only the tracks around the warm place and lay those anew, and leave the rest of the board as it is.
8. **A loose end at RT of `examples/brain`**, 0.2084 mm, was reported once and not found again on 1 January 2027: not in the default layout of two states of its source, nor in the package of a whole
   `nihilo fab`, where KiCad 7 finds no violation and no dangling track. Whoever sees it again keeps the `.kicad_pcb`.
9. **Many boards in one piece.** `fab` writes files for a single board: it puts no panel together, and has no price for one.

## 6. From things that work to things that are sold

What stands between a duck on a desk and a product, asked on 26 December. One rule decides where each belongs: what acts on the firmware in the same moment,
and is acted on by it, goes into the simulator. A field that is slow or goes one way only (heat in solids, stress, radiation, air) is solved apart from it and comes
back as a small model of a few numbers, which the simulator plays. What two chips say to each other is a package. Programs of others stay referees.

1. **A page to try a device in**: how it looks, how large it is, its button, screen, lamp and sound. It is about the form of a product and judges nothing; that is what
   `check`, `sim` and `fab` are for. It keeps pace with the clock on every phone, always, and whatever costs too much time is made simpler for it: the firmware stays the
   real one, a buzzer may be a tone, a supply ideal, a joint the small model of point 5. The way is open: the simulator is one piece of C, and clang builds it for
   WebAssembly as it is, but for `rt/host.c`. `examples/sentinel` is 1 MB then and plays 5 s in 1.0 to 1.4 s, 1.5 to 2 times as long as the native one.
   The sample of 26 December, made by hand, lies in [page](page/README.md). Whoever designs a device simplifies nothing for it. Every part of the registry brings its small form with it, the program takes as many of them as the pace asks for
   and holds screen, lamp and sound against the full run by itself; what can be pressed, turned, seen and heard it reads from the source. Only a part that somebody
   has written and that is too slow is named, with what its package lacks.
2. **Two grounds, and the mains behind a bought module.** It touches every crate, and gets dearer with each line that is written. See 3.6.
3. **Heavy pulses.** Nobody judges what a transistor bears for a millisecond (its safe operating area), and tracks are ideal while a device runs.
   [docs/LIMITS.md, "What can go wrong with a board that passed", 6]
4. **Belts, rods and play.** A belt is a mere ratio, a closed chain of links cannot be written, and the play of a gear stands in no number of `sim`. See 2.5 and 2.6.
5. **A finished board as one part of something larger**: its firmware as it is, its circuit reduced to what its plugs, its firmware and people notice, made and compared with
   the full run by the program itself, and opened only where it leaves what it was tried for. How, by whom, and when it is right: [small.md](small.md).
6. **Heat in solids**: the tip of an iron, and what else is hot beside the board. Of the parts on a board only those store heat whose package says what they weigh:
   the TO-252 of `transistor/mosfet`, `power/l78m05` and `power/lm317` should (0.33 g, "TO252 (DPAK) Package Information" of Diodes Inc.) when these packages
   change the next time, for it touches the locks of some forty projects; so should large coils and capacitors, where a document says it.
7. **Noise** of amplifiers and references, as one pass over the same circuit beside its run in time.
8. **Talk.** USB Power Delivery above 20 V, a way from `world/wlan` to a real network (a port of this computer is there, `WlanDoor`), sleep of the ESP32-C3 deeper than Light-sleep.
9. **Whoever puts it together**, as a package that says what it can: the shape of its jaws, what it lifts, where it reaches, how exact it is. A hand, one arm and two arms
   are the same question then. M009 looks at the way of a part and M010 at the key of a screw; nobody looks at the hand that holds the part. First what
   helps everybody: parts that come from above, with chamfers, one kind of screw, two faces to hold them by.
10. **Something to start from.** `nihilo init` has eight starts: blank, battery, wifi, sentinel, lever, gripper, arm and walker. An agent changes what is there and begins with no empty
   file. What a library of components is to whoever writes a page the circuits in `registry/block` are here; ten of the 21 are drafts, for no device with them has been
   through a whole `fab`. With [`nihilo dev`](view.md) beside both, writing hardware is close to writing a page.
11. **The sheets for hands in the language of whoever holds them.** `nihilo solids --words` writes the steps of assembly in any language for which there is a table. `order.md`, which
   says what to upload, what to choose and what to look at before one pays, and the sheet of the production test are English only. They need the same table: nobody should
   order a board from a page of which they understand half. Boards, after the page.

Three devices would measure most of it: a sign of electronic paper that lives half a year on its battery, a soldering iron at a USB-C charger, and a 3D printer.
