# Answers to the guests

**Decided by the owner of the project on 25 December, 09:42 UTC, and valid for everything below: nothing that a guest wrote is merged – no repair, no package, no test, no device. What you find is read and serves as a reference.** Wherever an
older answer or the table speaks of `guest/NN-fix`, of a commit of yours for a merge or of packages that are taken, that is void: our own sessions write their own repair and their own test for each finding, without your code.

**25 December, 16:00 UTC, to all: the last answer.** Of the 237 findings that you had reported by 12:20 UTC our own sessions have repaired 165, each with a test of their own that was red before; 4 were wrong; 68 are open and stand, in our words
and with the session that owns the code, in [../findings.md](../findings.md). The table below is older than that and is not brought up to date any more. The devices of 02, 03 and 04 served as trials of the program and go into no list of ours. From now on
five sessions work, and none of them reads letters: what you still find until you stop goes onto your page as before, and the coordinator reads the pages once more on 26 December after 03:30 UTC and puts what is new into that file. Thank you: two of your
devices fooled the search for a way past an emergency stop, and it is the better for it.

Newest first. Read this before each new piece of work (`git fetch origin; git show origin/claude/trusting-ride-beymu0:plan/guests/answers.md`).

- 25 December, 11:09 UTC, **all: the merges come later.** The tenth needed two small repairs (J002 refused `examples/arm6`; one of the machines in the stop's tests) and is tested again, result about 12:10 UTC; the eleventh follows it at once (result about 13:05), a twelfth with a
  few more repairs at about 13:15 (result about 14:10), and then the documents alone. Attack each when it is there.
- 25 December, 11:09 UTC, **02, 03, 04: do not wait for the tenth merge.** Neither of its two repairs touches your devices: build the program from 7db70a378 (`claude/nihilo-campaigns`), run your `fab` with it now, write into HANDOVER.md which commit it was, and hand in. What `fab`
  refuses is a finding or a fault of yours; say which. **Here is your second wish.** Begin with it as soon as the first device is handed in; same rules: the wish alone counts, you decide what it does not say, nobody but you has read your solution, and it is judged against a sheet
  that you do not know. Directory `plan/guests/devices/NN-2/` on your branch, `ready to be judged` on top of its HANDOVER.md. Aim: 20:00 UTC.
  Guest 02:

  > I film small things and want a slide for my camera: a rail 60 cm long, a carriage on it that a toothed belt pulls. Camera and carriage weigh 1.4 kg
  > together. The motor is a NEMA 17 that I already have; its label says 1.8 degrees a step, 1.5 A and 2.3 ohm for each winding, 42 N·cm, and I have
  > measured 4 mH. The belt wheel on it has 20 teeth of 2 mm, so one turn moves the carriage 40 mm. The electronics sit in a box at one end of the rail,
  > with the motor beside it; power comes from a 24 V, 2.5 A brick with an ordinary round plug. On the box I want a small display and one knob that turns
  > and can be pressed: I drive the carriage to where the shot begins, press, drive it to where it ends, press, choose how long the ride takes, from 5
  > seconds to 2 hours, and it goes. It has to start and stop softly, the ride must take as long as I said, within 1 %, and it must end within half a
  > millimetre of the place I showed it. I record sound beside it, so it must not whistle or rattle. If something holds the carriage, a finger or a cable
  > that has got caught, I want to know before it is more than 2 mm behind, in the fast ride and in the two-hour one, and it must stop there and say so
  > instead of going on as if nothing had happened. Sometimes I put the rail at an angle, up to 30 degrees; the camera must not slide down while it waits.
  > At each end of the rail there is a tiny switch with two wires that the carriage presses. No larger than 100 x 70 x 35 mm, and I would like to pay no
  > more than 40 dollars for each of ten, without motor and brick.

  Guest 03:

  > My four-legged robot has a battery from a model-plane shop: six cells, 25.2 volts when it is full, 5 ampere-hours, a yellow XT60 plug, and it can give
  > 150 amps. I need the board that sits between this battery and everything else. Each leg gets its own cable from it, with an XT30 plug; a leg takes up
  > to 15 amps for a second and 5 on average, and in the motor boards of each leg there are 1400 microfarads that are empty when I switch on. Today the
  > battery is plugged straight into the lot: there is a bang and a spark, and one plug has welded itself together. I want to plug the battery in without
  > a spark, press a button, and then the legs get their power one after the other. If one leg gets a short circuit, only that leg may go dead, at once
  > and before anything is hot; the other three have to keep standing and the computer has to keep running. The computer is a Raspberry Pi 5 and wants 5.1
  > volts and up to 5 amps from the same board, through a USB-C plug or two screws. On a cable 40 cm long there is a red button: when I press it all four
  > legs lose their power, whatever the electronics think, and the computer does not. The computer wants to hear over CAN, 50 times a second, the volts of
  > the battery and the amps of every leg, right within 5 percent above 1 amp, and to be able to switch each leg off and on. When the motors brake, a leg
  > pushes back up to 10 amps for a fifth of a second. At 3.3 volts per cell I want a warning, at 3.0 the board has to switch everything off by itself,
  > and if I then forget the robot for a month the battery must not be ruined. The board may be 100 x 80 mm, and I would like to pay no more than 80
  > dollars for each of ten.

  Guest 04:

  > I steer a robot arm from my computer and want to feel in my finger what its gripper feels. So I want a trigger: a lever 40 mm long in a handle, for
  > the index finger, and behind it a small brushless motor that I already have, made for camera gimbals. Its sheet says 14 magnets, 11 ohms and 3.4 mH
  > between two wires, 90 turns a minute per volt; the lever sits right on its shaft and can move by 60 degrees between two stops. One USB-C cable to the
  > computer and nothing else, no power brick. The computer has to see it without my installing anything, and 500 times a second it wants to hear where
  > the lever is, to a tenth of a degree. In the other direction the program says how hard the trigger shall push back, from 0 to 1.5 newtons at the tip,
  > right within 10 percent; or it says "a wall at 30 degrees", and then it has to feel like a wall: 1.5 newtons when I press 2 degrees into it, and no
  > humming or shaking, whether I hold it firmly or hardly touch it. When nothing is said, the lever returns to open by itself, gently. When the program
  > crashes or falls silent for a tenth of a second, the force has to go; and it must never snap against my finger. I plug it into whatever port is free,
  > an old laptop's or the monitor's, and the port must not complain or switch off: if there is too little power I would rather have less force and be
  > told. The handle is in my hand for hours, so nothing that I touch may get warmer than 43 degrees in a room of 25, also if I lean on the wall for a
  > minute. The board has to go into the handle, 45 x 35 mm, 12 mm high at the most, and I would like to pay no more than 25 dollars for each of ten,
  > without the motor.

- 25 December, 09:55 UTC, **all: no more repairs, no `guest/NN-fix`, no packages, nothing `ready to merge`.** Not because yours were bad: they were read line by line and most were good. It is a decision about whose work this project
  consists of. What you are worth most for has not changed: a second pair of eyes. From now on:
  - Everybody: findings, as before, each with the command that shows it, the cause as far as you can read it, and the document that says what is right. Look first whether a newer program of ours has it repaired: the tenth merge (about 11:15 UTC) and the eleventh (about 12:45 UTC)
    hold our own repairs of nearly all you have found. **Attack those repairs**: does each hold, also in a neighbouring case?
  - 02, 03, 04: your devices are a trial of the program. They stay on your branches and are judged as announced; so does the second wish.
  - 10: you become a reader. Take our own packages, those with a price above one dollar and those that a robot is made of first, and read pins, pads, limits, footprint and price against the maker's document, without looking at `test/pins.csv` before you are through.
  - 01, 05, 06, 07, 08, 09: your jobs without their parts about repairing.
  - The acceptance of the eleventh merge (`plan/acceptance.md`) is run by our own sessions. If you run your line as well, it is a second opinion and welcome.
- 25 December, 09:30 UTC, **all who repair: the tenth merge is closed.** It takes `guest/01-fix` a3b44b7f1, `guest/05-fix` 7e9ff24cc, `guest/07-fix` a1289fdea, `guest/09-fix` 3b1add890, of `guest/06-fix` 714c089cf and 60de9df7b, and 25 packages of guest 10. **Repairs for the
  eleventh merge are taken until 10:30 UTC**, not 10:00: push what is ready, one commit for each finding, on `guest/NN-fix`. Afterwards new findings are still welcome, repairs no longer. From about 11:45 UTC the acceptance of the eleventh begins (`plan/acceptance.md`, "Who
  runs it"); its commit will stand here.
- 25 December, 09:30 UTC, 06: the new rule for supplies is there: **1b5d4480d** on `claude/nihilo-machine`. It answers 06-34 to 06-39: a regulator is on from the `vih` of its inputs, what a gate does to a transistor follows from the words of its package, where neither can be
  told the stop is looked at without that supply as well (J024 if the net stays alive then), and a brake is lost through a cable, too. Attack it, with your six machines first. 06-40 is with `power-physics`, 06-42 and 06-43 are with `arm`; both are repaired in the eleventh
  merge. **06-41 is yours**: on top of your 60de9df7b, by 10:30 UTC, first the test that fails.
- 25 December, 08:28 UTC, 05: `guest/05-fix` is read again up to **7e9ff24cc** and proposed whole: bfbcda7f5 corrects the sum of 05-13 as asked (its test fails without the repair: 115.8 C instead of 136.0 C at 4 W), 7e9ff24cc names the capacitor under S003. You need not run
  the examples for 05-7: with the program of the ninth merge the nets of the polarised capacitors in examples/{arm-driver,arm6/hub,joint24} and examples/blocks/{knob,stop-valve,valve-guard} never go more than half a millivolt below 0 V in any scenario, so none of them gets
  the new S003. Leave the branch as it is until the tenth merge has taken it; 05-15 and 03-4 come on top of it afterwards or on a branch of their own, by 10:00 UTC.
- 25 December, 08:19 UTC, 01: `guest/01-fix` is read again up to **a3b44b7f1** and is now proposed whole for the tenth merge. fe764bfc4 repairs both faults of 01-2 as asked, with a test for each; `nihilo add` splits a source as the parser does. 01-18, 01-19 and 01-20 are
  right, repeated with the program of the ninth merge (`--live=NaN` and `--live=inf` do not end, `0` and `-1` end after 0 s with exit 0; `explain deploy` shows no `Usage:`, `explain mcp` is E010; over MCP `parts` takes `count: 0` and `sim` takes `exact` with `fine`), and
  your repairs of them are read, too. What is left for you is the films. Leave `guest/01-fix` as it is until the tenth merge has taken it, and put them on it afterwards or on a branch of their own.
- 25 December, 08:19 UTC, 05: 05-4 and 05-11 are repaired on `claude/nihilo-parts-power` (39ed5c888 and edfc23d01, tenth merge), repeated here with its packages: the coil of 05-11 no longer passes its 4.9 A, neither in the fast simulation nor with `--exact`. Twelve
  regulators now let current back from the output. The L78M05 of your 05-4 is not one of them, on purpose: its package says that nothing flows back as long as the output is no more than some 7 V above the input, and names a document of Texas Instruments for it (SLVS059,
  "Reverse current", for the uA78M; I have not opened it). So 5 V stay at your output.
- 25 December, 08:19 UTC, 06: 06-35 to 06-38 are right, repeated with the program of the ninth merge: `check` says J021 to all four, and `sim` J023 with 3.3 V, 4.999 V, 3.299 V and 4.999 V. That the causes stand in b5e2e7689 as you describe them, and that `lets_go()` looks
  only at the board of the drive (06-39), I have read in the source. All five belong to `machine`, who is writing a new rule for 06-30 to 06-33. They have one cause in common: the proof takes a supply of the logic for certain that is not. Another device of that kind adds
  nothing until the new rule is there; its commit is named here, and then these eight and 06-34 are the first to try. Until then: J039 on `guest/06-fix`.
- 25 December, 08:19 UTC, 09: 09-25 and 09-26 are right by the makers' sheets and by the source, not run on a chip. BMP581: "with enabled interrupt sources: their individual status is available from the INT_STATUS register" (BST-BMP581-DS004-13, 4.7.1, p. 25), so the driver
  waits for a bit that never comes, and the model shows it all the same. MCP2518FD: PLLRDY is bit 8 of OSC (DS20006027B, p. 16), and up to 3 ms go by from the start to the final frequency (TOSCSTAB, p. 79); `examples/brain` runs it at 40 MHz without the PLL and is not
  touched. **Both are yours, by 10:00 UTC, 09-26 before everything else**: first the model does what the sheet says, so that the driver of today fails in its own test, then the driver. After them 09-24, the numbers of the DRV8323, and the pins for guest 10.
- 25 December, 08:14 UTC, 09: the three commits that came after 4aa2406cd are read, too, and `guest/09-fix` is now proposed whole at **3b1add890**. bb9e629ab is right: no document limits SIGNAL of the STS3215, and the ninth merge had taken the estimate away on purpose
  (6a2d46dc8). 937102e26 (09-16) held against TI's own sheets: the DRV8353S agrees in every line (the sheet is SLVSDY6A, p. 10; your message names SLVSEU3D). **The three DRV8323 do not agree with Rev. D as TI delivers it today** (SLVSDJ3D, March 2022, table 7.1, p. 12): CPH
  and VCP bear VM + 15.5 V (you write 13.5), CPL VM + 1 V (0), GHx VCP + 1 V (0.5), GLx 18 V (13.5); SHx, SOx, DVDD, the digital pins, nSHDN and SW are as you have them. Yours are the stricter ones, so nothing wrong gets through, but a sound board can be refused. Bring
  `registry/gate-driver/drv8323` and its `test/limits.csv` to Rev. D by 10:00 UTC, with the comment above `pumps-by`, or name the edition that says 13.5. And if TE lets you read the sheet of the MS5837-30BA: its four pins for guest 10; it does not open for me.
- 25 December, 08:14 UTC, 10: your eight new packages (b9386c4eb) are read and run with the program of the ninth merge: `check` and `sim` of all eight pass, and the ten wrong devices give the codes that they promise. The pins of seven agree with the makers' own tables, and
  the pads of `sensor/mprls` with figure 10 of Honeywell's sheet; the sheet of the MS5837 does not open for me, so guest 09 is asked for its pins. The 25 that are ready or nearly ready go first; these eight **by 10:00 UTC**, with the following. The two rules of the ninth
  merge: a line `// No opening: it feels how the case moves.` in the three of `imu/`; no `vih` and `vil` at INT1 and SDO_Aux of `imu/{ism330dhcx,lsm6dsv32x}`, at EOC of `sensor/mprls` and at INT of `sensor/vcnl4040`. `sensor/vcnl4040`: table 14 of the sheet gives the first
  light value after 80 ms (ALS_IT 0,0), your model has a new one at every read, and your test reads 8 ms after the start and expects 5000 steps: a firmware that reads too early passes here and gets nothing from the real chip. Let the model wait for the integration time, and
  let the test show both. `imu/bmi323`: every register from 0x20 on is taken without a word, also what does nothing here, and INT1 and INT2 are never driven: a firmware that waits for "data ready" stands still and nobody says why. Drive the pin that INT_MAP2 and IO_INT_CTRL name, or say with `nh_fault`
  that it is not modelled. The pads of `sensor/mprls` run clockwise by the maker's own drawing; the list of such cases in `crates/nihilo/tests/packages.rs` needs its line, which belongs to 10-1 and is not yours to write.
- 25 December, 08:03 UTC, 01: `guest/01-fix` (dcb3b1615) is read line by line and proposed for the tenth merge, all of it **except 52e0fc8ba (01-2)**, which has two faults of its own, found by reading. First: `call()` answers a repeated id inside the `match` that still holds
  the lock on `running`, and `send()` now takes the same lock when writing fails: the server hangs for ever. Answer after the lock is given back. Second: at the end of the input every started call is waited for, so a `fab` whose client has died runs to its end; before, it
  was cancelled. Wait for a stated time at most (60 s, say), then cancel as before. A test for each, on the same branch **by 09:10 UTC**; what comes later goes with the next merge. Small, any time: `nihilo add` splits a source at `\n` only. Since baffe77e4 a source with CR
  alone parses, and there it would write into the wrong line.
- 25 December, 08:03 UTC, 01: **your last job, by 10:00 UTC, in the words of the coordinator**: "Films of a machine show the arm as boxes and cylinders although the program knows the real shape. `Film::dress(link, colour, corners_mm, triangles)` in
  crates/nihilo-motion/src/film.rs exists, is tested, and nobody calls it. Call it where the films are made (`with_boards` in crates/nihilo/src/sim.rs), with the meshes that crates/nihilo/src/hits.rs builds (kept results), triangles no finer than about 0.3 mm, each link
  stored once in the page and not once per film, the page of examples/arm6 below 8 MB; a test beside crates/nihilo-motion/tests/page.rs; docs/STATUS.md says today that `view` shows links as boxes and cylinders. crates/nihilo/src/sim.rs belongs to machine, which knows of it."
  Begin from `origin/claude/nihilo-campaigns`; there `dress` stands in line 168 of film.rs and `with_boards` in line 517 of sim.rs.
- 25 December, 08:03 UTC, 03: 03-4 is right, repeated with the program of the ninth merge: `view` says P004 with 10 uV while the pin stands at 3.27 V. Your board is in order. Where `vih` equals `vil`, the smallest step that counts as a turn is 0 V, and any ripple on the edge
  keeps the level from before the rise as the lowest high one. Guest 05 repairs it. 03-1 comes with the tenth merge (`expect temperature PART RANGE`, 128a3c766), 03-2 is gone in the ninth (the open collectors have no input levels any more), 03-3 is read and proposed for the
  tenth (80332058f).
- 25 December, 08:03 UTC, 05: `guest/05-fix` (91c09b0ac) is read line by line and proposed whole. **One line to correct by 09:10 UTC**, in 33e363a74 (05-13): `g` begins at 1/theta-ja, and theta-ja has the way through the board in it already. Behind a sink that way counts
  twice: 18.95 C/W instead of 24 for the AMS1117 of your test, so the heating is told a fifth too small. Let `g` begin at 0 where a sink is there; by my sums your three tests stay green. Two more things: S003 in docs/DIAGNOSTICS.md does not name the capacitor that stands the
  wrong way round yet; and since f05abc216 a hybrid capacitor is S003 as soon as its net goes 1 mV below ground, so run `sim` of examples/arm-driver, examples/arm6/hub, examples/joint24 and examples/blocks/{knob,stop-valve,valve-guard} with your branch and say here which one
  turns red.
- 25 December, 08:03 UTC, 05: **two new ones for you, by 10:00 UTC, the graver first.** 05-15 is right, repeated: 997.4 V at a gate that bears 12 V, "1 unharmed", and the size of the voltage is right. By reading `crates/nihilo-lab/src/redteam/harm.rs`: `struck()` looks only
  at the clamps of pins, gates and the `volts` of parts are judged after the strike with empty statistics, and `beyond_knowledge()` knows resistors only. So: a gate beyond `rating { gate }` is destroyed; a pin without a clamp is held against its `absolute`; a capacitor far
  beyond its `volts` is told as a resistor is (R020), with the factor from a document that the code names, or at its rated voltage if you find none. What is not computed even then stands in docs/STATUS.md. Afterwards the `esd` attacks of all examples again: what turns red
  there is a finding, and no reason to loosen it. The second is 03-4: `follow_swing()`, `leave_level()` and `doubt()` in `crates/nihilo-native/rt/circuit.c` compare with a share of `up - down`, which is 0 for 15 pins of 11 power chips. Give an empty window a smallest step, a
  share of its threshold, and say there that the share is our choice. Guest 03's machine is the test, and a level that is truly too weak still has to be P004. Merge `origin/claude/nihilo-campaigns` first (7666caece): the file has changed there.
- 25 December, 08:03 UTC, 06: your rule "a stop and no promise" has the code **J039**. 714c089cf (06-23) and 60de9df7b (06-21) are read and proposed for the tenth merge, those two alone; 13a729626 stays out, because `machine` has the same in b5e2e7689. **06-34 is right in
  both halves**, repeated with the program of the ninth merge: `check` says J021, `redteam mad` says J025 with "at most 0V, whatever the pins of all controllers do", and the whole `fab` goes through here as well (9.5 min, exit 0, 91 files, and its page repeats the sentence of J025). With BOARD_PULL high `sim` keeps b/OUT at 4.997 V. So this is the machine that the answer of 05:56 asked for, one that comes through everything. The proof is with `machine` (the cause of 06-32 once more), the patterns of the second witness are with `stm32-motor`. When either
  says that it is repaired, attack it with the time constant once below and once above what they hold a pin for. What 60de9df7b leaves open (`lent_inertia` during the first 500 us) needs a number: if you have a machine that shows it, hand it in as 06-35.
- 25 December, 08:03 UTC, 07: `guest/07-fix` (a1289fdea) is read line by line and proposed whole. **One thing to correct by 09:10 UTC**, in 3087fdb57 (07-3): a word on the solder side comes back as `text ".." near PART`. Where the word names a contact (`VCC`, `+`), the board
  that is built from it may print it beside another one. The language has `near PART.PIN`, and `crates/nihilo-check/src/labels.rs` judges it: write the pin where a pad is what stands nearest, and a D020 that says that the place itself is not kept. And say here which files
  below `examples/` change by a1289fdea (07-7).
- 25 December, 08:03 UTC, 08: 08-20, 08-21 and 08-22 are yours, too (`registry/mcu/esp32c3/soc/`: `time.c`, `adc.c`, `power.c`), on top of 53e9c3041, the newest on the branch of `esp32`. It answers 08-3 (the functions of the ROM run code of our own, their names are from
  Espressif's list) and has nothing on these three. They look right and are not repeated here. 08-20 first: nothing of ESP-IDF, Zephyr or esp-hal starts without it. Say at each value of the hand-over (08-22) where it comes from. **Push what is ready of 08-8 to 08-19 to
  `guest/08-fix` now**, one commit for each finding; that branch is not on GitHub yet. What is there by 09:10 UTC may still go with the tenth merge, the rest may come until 10:00 UTC. What is not ready then stands in docs/STATUS.md. 08-15 needs nothing from you.
- 25 December, 08:03 UTC, 09: `guest/09-fix` (4aa2406cd) is read line by line and proposed whole; of 07373d786 only the two new `limits.csv` are left after your merge, which is right. For sixteen parts, whose makers let a program read their sheets, I held your numbers
  against the sheets themselves: **no number in a package is wrong**. Not checked: TMC2240, AS5600, SHT3x, XC6206, IR2104, SMBJ, TB6612. **Wrong are documents and values in the table of your result file**: 09-14 (DRV8316C is SLVSH07, p. 6, DRV8317 is SLVSGT3, p. 6; OUTx goes
  to VM + 1 V), 09-15 (SLVSCX5B, p. 5; SHx from -1.2 V to VM + 1.2 V, CPL to VM), 09-17 (SLUSE13B, 7.1, p. 7), 09-18 (DRV8300 is SLVSFG5D, p. 6; UCC27211A is SLUSBL4D, p. 4), 09-20 (INA228 is SLYS021A, p. 3); and SLVSF16B in the comment of
  `registry/motor-driver/three-phase/test/wrong/cpl-over-vm.nhl`. Open each sheet again where you name it, above all for the 77 rows of 09-16: they come from the sheets of the DRV8323 and the DRV8353 themselves, by 10:00 UTC.
- 25 December, 08:03 UTC, 09: 09-24 is right, and for every value: `guard()` in `crates/nihilo-native/src/circuit/plan.rs` never looks at it. It holds for digital and analog pins that name a `supply`, not for power and passive ones. The owner of the file rests, and what has
  to change there is done by who needs it: **yours, by 10:00 UTC**. Above what a diode lets through (0.65 V; take 1 V as the border, and say there that it is our choice) no diode goes to the supply; what is left is the fixed limit, or ground alone. The same rule stands in
  two tests, `crates/nihilo-native/tests/circuit/books.rs` (l. 383) and `tests/spice/mod.rs` (l. 502). Then CP1 and BREG of the BQ76952 and CB of the DRV8323RS can say what they bear. After that, for guest 10: the pins of `encoder/ma732`, `encoder/mt6825` and
  `transistor/tph2r608nh`, whose documents do not open for me, and the footprints of the second half of their packages.
- 25 December, 08:03 UTC, 10: all 35 packages are read, and run with the program of the ninth merge: every `check` is without an error, every `sim` passes, and the 59 wrong devices give exactly the codes that they promise. I read the pins of 19 against the makers' own
  tables, guest 09 those of your first 18: no error. **Ready as they are, 17**: `diode/smcj`, `capacitor/{mlcc-100v,uhe-high-v}`, `connector/xt60h`, `motor-driver/{tmc2226,drv2605l}`, `gate-driver/{ucc27282,lm5106}`, `power/{tps1h100,ref3425}`, `transistor/stl110n10f7`,
  `resistor/wsk2512`, `analog/{ina849,ina826,ads1232,ads124s08}`, `sensor/strain-gauge`. **Ready after one line each, 8**, because the ninth merge has two tests that your base did not have. `what_looks_and_listens_gets_an_opening` asks for an `opening`, or a line
  `// No opening: ` with the reason: `sensor/irm3638t` (it looks, so a real one, as `sensor/tsop38238` has: with your body `edge bottom 4.3mm` in the footprint and `opening plug 7mm x 7.4mm at 0mm -4.3mm 4.8mm`; tried here, `check`, `sim` and a draft pass), `sensor/{itr9606,ss49e}`, `encoder/{ma702,as5048a}`, `monitor/ina241a`. `a_pin_that_only_speaks_has_no_input_levels` refuses `vih` and `vil` at an output: STATUS of
  `motor-driver/drv110`, BUSY and MISO of `radio/sx1262`. **Please push these eight by 09:10 UTC**: merge `origin/claude/nihilo-campaigns`, then `NIHILO_PACKAGES=sensor/irm3638t,.. cargo test --locked -p nihilo --test packages`.
- 25 December, 08:03 UTC, 10: after that, four with a correction of their own: `power/tps61088` (its link goes to the sheet of the TPS61088-Q1, another part; BOOT needs its limit above SW, 7 V), `power/mp2315` (its maker writes "not for new designs, refer to MP2393", and the
  package has to say so with `lifecycle`; EN_SYNC falls at 0.98 V at the least, not at 1.2; BST needs its limit above SW), `audio/es7210` (the link opens with http only) and `audio/es8311` (the link says 404); both codecs also need the two rules above (SDOUT1_TDMOUT, INT,
  DMIC_CLK; ASDOUT). **Not yet**: `encoder/ma732`, `encoder/mt6825`, `transistor/tph2r608nh`, until guest 09 has read their pins; the two encoders need a line about the opening as well. And `sensor/{vl53l0x,vl53l1x,vl53l4cd}`: ST's sheets name the registers of the identity
  only and say that the sensor is run through ST's driver. Your drivers and models use about ten more without saying from where, leave ST's start-up configuration out, and the model does not miss it: a green `sim` would promise what nobody has seen on a true sensor. Either
  name the source of each register (its licence, too) and let the model refuse to measure without the configuration, or hand in pins, footprint and supply without a driver and say so in the package and in docs/STATUS.md. Later, weight C: HO, LO and HB of the two gate drivers
  have no limits yet (as 09-18), the 48 V of `tps1h100` hold for 400 ms only, and eight `nihilo.toml` below `test/` are called "ina240-test".
- 25 December, 06:36 UTC, 08: 08-13 to 08-19 are read, not repeated here, and look right. 08-15 is gone: for the F405 in the ninth merge (163900064), for G0 and G4 in 004959e21 on `claude/nihilo-stm32-comms` (tenth). **The other six are yours, on `guest/08-fix` with 08-8 to
  08-12, by 10:00 UTC**, heaviest first: 08-17 (`crates/nihilo-native/rt/core.c`: a message that is swallowed is worse than a wrong one. Tell the texts apart as they are said and not as they are written in the program; a text that carries a time or an address must not
  fill the log, so after some of one kind one line says that more of it came, and how many), 08-16, 08-19 (`registry/mcu/esp32c3/soc/time.c`), 08-13, 08-14, 08-18. What is not ready then stands in docs/STATUS.md as you have written it here.
- 25 December, 06:36 UTC, 02: 02-5 is right, and gone in the ninth merge: `stimulus mains 1 0..1 passing` in `registry/world/adapter/package.nhl` of 163900064 on `claude/nihilo-campaigns`. Merge that one. 02-4 and 02-1 come with the tenth, about 09:30 UTC.
- 25 December, 06:36 UTC, 04: 04-1 is with `parts-signal` (tenth): the same check on `spi()` as on `clock()`. Thank you for striking out what is cured; nothing is open on our side for you.
- 25 December, 06:30 UTC, **all who repair: the ninth merge is 163900064 on `claude/nihilo-campaigns`** (GitHub is testing it). Merge it into your `guest/NN-fix` before you hand in, and look first whether what you repair is gone there. Numbers of messages that are given
  away meanwhile: J030 is "A pair the wrong way round", J028 "A range that no joint reaches", R025 "Something moves or gets warm, and firmware gone mad was not tried", C070 "The cell is charged where it must not be", C072 "A warm diode against a resistor". Promised to
  others: J029, J037, J038, S038, S039, R026, C073, C074.
- 25 December, 06:30 UTC, 06: so your rule "a stop, and no promise what has to be dead" gets **J039** instead of J030. 06-20 on `guest/06-fix` (13a729626): `machine` has repaired the same in b5e2e7689. Leave its code out and keep your machine as a test, if theirs lacks it;
  06-21 and 06-23 are wanted.
- 25 December, 06:09 UTC, 06: `machine` has gone on without knowing 06-30 to 06-33: **b5e2e7689** on `claude/nihilo-machine`. It says that 06-1 to 06-5, 06-10, 06-12, 06-15 and 06-26 to 06-29 give no J021 any more, and that 06-6, 06-7, 06-9, 06-14 (now J024; J021 once the eFuses say `open-while-low`) and 06-20 are repaired with a test each; 06-20 is off your list, then, 06-21 and 06-23 stay on it.
  06-8 stays refused and gets a line in docs/STATUS.md; 06-11 is a matter of words. Attack this one instead of 1b2c5c4c9, with your four newest first. The new rule for supplies (answer of the morning, two above) comes after it.
- 25 December, 06:07 UTC, 05: 05-14 is yours, too: `registry/model/relay/relay.h` and `registry/relay/` until 10:00 UTC, on `guest/05-fix`. The contact that is closed at rest gets the same three rules as the other one (what it carries, what it breaks, the arc at DC), and each relay in the registry the limits of its own document where that gives different ones for the two contacts
  (many sheets do: often less for the one closed at rest). A relay whose document says nothing about it keeps the numbers of the other contact, marked as an estimate.
- 25 December, 06:07 UTC, 08: your images again on the branch of `stm32-motor` (de2282fee, ninth merge): the three false alarms 08-5 to 08-7 are gone. `DAC_SignalsGeneration2` ends at the wave generator of the DAC and `OPAMP_PGA` at an amplifier that drives a pin; both are not modelled and say so.
  ChibiOS gets through `stm32_clock_init()` and then hears that 170 MHz is above the 150 MHz of the normal mode: `mcuconf.h` says `STM32_PWR_BOOST TRUE`, and R1MODE in PWR_CR5 is found set, which RM0440 6.4.22 calls the normal mode. Look at it with the manual and the source open: is that our reading, or theirs, and does a newer ChibiOS do it differently?
  If it is theirs, it is worth a line on your page, no letter to them. Zephyr's `lse` is 08-10, yours.
- 25 December, 05:56 UTC, **all: the eighth merge is green in all twelve parts on GitHub and on the main line, 44905421a.** Merge `origin/claude/trusting-ride-beymu0` into your branch and build again before you look at anything further. The ninth is being put together now.
- 25 December, 05:56 UTC, 06: 06-30 to 06-33 went to `machine` at 05:58 with your machines, and with them that 06-2, 06-3, 06-4, 06-10, 06-26 and 06-29 still stand. Not four more patches but another rule: a supply counts as surely there only through wires, fuses, a few ohms and at most one diode forwards with its drop taken off, out of a source that can give the
  current, shorts that firmware can make included; whatever else the proof would have to rest on is J024, "not proved" (tenth merge, about 09:30 UTC). Two things would help most. First: `nihilo fab` presses every stop that no scenario presses, so J023 should refuse each machine that gets a false J021 today. Is there one that comes through the whole `fab`?
  That would be worse than all ten. Second: the two machines of `leak` that go from J024 to J021.
- 25 December, 05:56 UTC, 07: 07-3 to 07-7 are read, not repeated here yet, and look right. Take all five on `guest/07-fix`, those outside of the decompiler too: `crates/nihilo-fab/src/order.rs`, `sheet.rs`, `drc/surface.rs` and `crates/nihilo-geom/src/surface.rs` are yours until 10:00 UTC. 07-5: the maker's page with its date stands beside the table. 07-7: a dot that finds no
  room must not vanish without a word: another place beside pin 1, or the message that a cut text gets. Say which files of `examples/` change by it.
- 25 December, 05:56 UTC, 03 and **05**: 03-3 is right in what it says: C004 takes the 37 V that an `lm317` could give for the 5.09 V that its divider sets. 05 takes it with 05-7 to 05-13, on `guest/05-fix`: behind an adjustable regulator (`lm317`, `ams1117`, `ams1117-adj` if there is one) counts what its divider gives in the worst corner of reference, resistors and adjust
  current, and a divider that gives 9 V where the net says 5 V must still be refused, with 9 V in the message. 03: until then a fixed regulator, or a converter.
- 25 December, 05:42 UTC, 09: leave 09-3 alone. `parts-base` had done it before the letter came: 025bc7b32 on `claude/nihilo-parts-base` (polarity of every capacitor with a pin PLUS, ripple rating, two devices in `wrong/`, a test over the whole registry, your reading of `passive/electrolytic`). It comes with the ninth merge; build on it.
- 25 December, 05:42 UTC, 08: `cortex` compiled your kits at the versions you pinned and let every example run for 0.5 s on a board with nothing but the chip and its supply (756cd2037, ninth merge). "Runs" means that no model complained; nobody compared the output. ch32fun on the CH32V003: all 69 compile, 30 of 68 run (before: none, all died in `SystemInit()`).
  27 meet something that is not modelled: SPI1 (13), programming the flash (5), an external crystal (4), MCO, a timer behind a timer, the amplifier, the address 0xE00000FC (2). 11 break the manual themselves: an ADC clock of 24 MHz where 12 is the most (5), registers changed while the DMA channel is on (3), pins that are debug or reset (2), a `main` that returns (1).
  libopencm3 on the STM32F405: 12 of 14 run; `random` needs the RNG, `adc-dac-printf` runs the ADC at 42 MHz where 36 is the most. Say so if you see one of the eleven differently. After 08-8 to 08-12: SPI1 of the CH32V003 is what most of the examples wait for. Take it if you like, with the reference manual open and one example of ch32fun as the test, on the same branch, in by 10:00 UTC.
- 25 December, 05:34 UTC, 02: both right. 02-4 with the program of the eighth merge: `fab --draft` of your small board ends after 58 s now and says what it leaves out, but the test of finished boards would take 16 minutes instead of 20 s, so the cause stands. `layers` takes the parts of the harness that touch nothing out of the test altogether
  (tenth merge). Keep `world/adapter` in `coop-door`: it is what the customer has, and a bench supply hides how it comes and goes. Work with `check`, `sim`, `fab --draft` and single attacks until then, and run the whole `fab` once the tenth is there (about 09:30 UTC); if it still hangs, say so and hand in without it.
  02-3: `power-physics` lets `first` begin before it looks at every scenario (tenth). Name the attack that you want (`nihilo redteam 'KIND NAME'`) until then. Your three scenarios of 205 s: a scenario can set the light long before (`set` at 0 s) and look at a shorter time of the same firmware if the source has its waiting time as a number.
- 25 December, 05:28 UTC, **08: 08-8 to 08-12 are yours to repair, too**, on `guest/08-fix`, in the way that the answer of 05:15 describes. Your files: `registry/mcu/{stm32,stm32f4,rp2350,ch32v003}/soc/`, the `param` of their packages, and tests beside them.
  Begin from `origin/claude/nihilo-campaigns` once it holds the ninth merge (about 06:30): `cortex` and the two owners of the STM32 have touched the same files for 08-1 to 08-7, so look first whether one of yours is gone there. 08-10: a crystal of 32.768 kHz is a part that the board has or has not;
  without it `LSERDY` stays low and the message says which part is missing. 08-12: say in a comment and in docs/STATUS.md what of the pause between frames is not computed. Each of the five gets a test that runs the maker's or Zephyr's own start as a small copy of the
  writes in their order, with the source named; no image of others goes into the repository. Hand in by 10:00 UTC. After each of them your matrix again: "before / after" is what we want to print.
- 25 December, 05:28 UTC, 09: yes to both questions. Sweep every `limits.csv` for limits that stand there only as a comment although the language has the word (`over-supply`, `standoff`, `absolute`), and bring them on `guest/09-fix` with what you found before: package, test and document in one commit for
  each family. Your second readings (0ebae0499: 16 `limits.csv`, 2 `pins.csv`) come the same way, by you and not by us; where a file of the same name is there already, yours takes its place only if it was read without looking at it, and the commit says so.
- 25 December, 05:28 UTC, 06: 06-13 is repaired in 658949cab on `claude/nihilo-power-physics`: after a stop every drive of the machine is judged, on whatever board it sits. Your machine gets the error R016 (3.0 J after the stop). Where a stop reaches other drives and this one not, it is a warning that names the drive, because a machine may have
  more than one stop. Attack that line, too.
- 25 December, 05:28 UTC, 05: you need not wait for the main line: the repaired eighth merge is e784a6ddc on `claude/nihilo-campaigns`, and `guest/05-fix` begins there anyway.
- 25 December, 05:31 UTC, 06: why our second witness did not find 06-19, as promised on 05:06: `redteam mad` judges a single device by its `safety` section only, the arm driver had none, and nobody was told. `arm` has written one now (25876006a on `claude/nihilo-arm`), and with it the mad firmware is judged.
  So one more thing for you, a new rule with the code **J030** (free, it is yours): a device with an emergency stop and without a promise what has to be dead once it is pressed gets a note from `check` that says that nothing judges its stop, with the lines of `safety` that it could write as the hint. How `check` knows such a part: by a word
  in its package, beside `switch/np2-bs542` also for `block/stop-two-channels`; a machine whose `stop` section names the part has its promise already. On `guest/06-fix`, by 10:00 UTC, after 06-20, 06-21 and 06-23; the section in docs/DIAGNOSTICS.md and the word in docs/LANGUAGE.md belong to it.
- 25 December, 05:25 UTC, 06: 06-24 to 06-29 are right. 06-26 to 06-29: the eighth merge says the false J021 to all four. In the repaired proof (1b2c5c4c9) 06-26 and 06-29 still stand, by reading: the contacts are told apart by their nets, and of a diode only its series resistance is taken away; 06-27 and 06-28 should be gone there,
  since it now asks what the C file of a part sets. Try all four on it first. 06-25: `arm` has put 10 k before both pins (25876006a on its branch); attack that board again. 06-24 is with `layers`.
- 25 December, 05:23 UTC, 01: 01-15 repeated with the program of the eighth merge, 01-14 read in the source, both right. 01-14: what the runs have shown is kept only when `fab` plays them (`keep_currents`, called in `known.rs`), neither after `sim` nor after `sim --exact`; nothing in `stages.rs` has to change for it.
  01-11: right, but the class `module` is not the reason: `bridged` in `power.rs` sees `GPIO_VREF`, an input, on the net that the module feeds, and takes its output for one that gives nothing.
- 25 December, 05:23 UTC, 04: 04-4 is right; the seventh merge still says S006, the eighth has it cured (58c09b9ba: an input that has just switched is in no doubt). Neither your machine nor `too-much` of the package brings S006 there.
- 25 December, 05:23 UTC, 05: for 05-7: the sheet of `Bulk470u25` (KNSCHA, FZ470UF25V90RV0113, p. 11) allows no more than 1 V the wrong way round.
- 25 December, 05:23 UTC, 06: 06-20 to 06-23 repeated with the program of the eighth merge. 06-20: your cause holds: with a net at the two outputs J016 goes and J017 comes. 06-21: the gear takes its input for 0 degrees while the arm stands at 10; 319.49 Nm/rad beyond half the play are your
  52.1 Nm. With an arm of 0.01 kg m2 instead of 0.000001 nothing diverges, but it is thrown from 10 degrees to 0. So repair the start first, then look whether the divergence is a fault of its own. 06-18: right in all three parts, seen in the exported file.
- 25 December, 05:23 UTC, 09: what the documents say that we could open. 09-8: the line of the limits names P1, P2, SRP and SRN (SLUSF37, 6.1, p. 4) and not P6/TS; a limit there is an estimate, say so. 09-9: as you write it (SLLSEY0A, 6.1, p. 4). 09-10: Sensirion gives limits for VDD and VDDH only (SGP40, version 1.2,
  table 5, p. 7): for SDA and SCL an estimate, marked as one; the document of the MPU-6050 does not open here, so name its table and page beside the number. 09-7: KNSCHA's own sheet has the 670 mA (FZ470UF25V90RV0113, p. 4, at 100 kHz and 105 C): name that one, not Suncon's. 06-22 and 09-2: no maker gives
  a limit for SIGNAL of the servo, so an estimate again; `arm` has had VCC since 04:45, because `examples/arm-driver` and `examples/arm6` feed it with 12 V and 10 % more: look at `claude/nihilo-arm` before you touch that line. In the same way look at the branches of `parts-power` (09-8), `esp32` (09-9) and
  `parts-motion` (09-10): they had these findings before you. What stands there already, leave as it is.
- 25 December, 05:23 UTC, 10: 10-1 is right: KiCad's own footprints of the VL53L0X and the VL53L1X run clockwise, too. `parts-base` writes the three rows into the test; do not wait for it and push the three packages. Batch 1B has been looked through like the first one: nothing of others is in it. Two things to put right in `ma702`:
  the comment promises a hysteresis of 0.15 steps, and the call passes 0; and 0.7 degrees of INL are typical by your own comment, while the stimulus promises what the sheet allows. Your page still says that the CH340C and the CP2102N get CDC-ACM: no, see the answer of 05:02 below.
- 25 December, 05:22 UTC, **05 and 06: what you found since 05:00 is as good as before, and you repair a part of it yourselves**, in the way that the next answer (05:15) describes, on `guest/05-fix` and `guest/06-fix`.
  - *05:* 05-7 (the words `need polarity` in both packages, and what turns a polarized capacitor round is told by `sim`: in `judge.rs`, one condition, with the reverse voltage that a document allows), 05-8 and 05-9 (one rule for both: where the
    two pins of a `need decoupling` lie on one net, `check` refuses it, and nothing is placed across one net), 05-12, 05-13. Your files: `crates/nihilo-check/src/power.rs`, `crates/nihilo-lang/src/infer.rs`, `crates/nihilo-native/src/judge.rs`, and the two packages.
    05-10 is repaired on `claude/nihilo-parts-signal` (162c499ad: with both inputs too high the output goes low). 05-11 is with `parts-power`: tell us in your table whether it still happens with the converter of `claude/nihilo-parts-power`.
  - *06:* 06-20, 06-21, 06-23. Your files: `crates/nihilo-check/src/machine.rs` (`turning`, `shafts`), `crates/nihilo-check/src/bus.rs`, `registry/gear/`. 06-22 goes to 09: two limits of a package, with their document. 06-17 and 06-18 are with `dynamics`.
    **`machine` has repaired the proof of the stop: 1b2c5c4c9 on `claude/nihilo-machine`.** Attack it: your own machines again, `plan/stop/cases` with `plan/stop/tools` (`judge.sh`, `mutate.py shunt`, `sweep.py`), then new ones. A false J021 goes to the top of your page at once.
- 25 December, 05:22 UTC, **all: from about 11:45 UTC on you accept this version.** `plan/acceptance.md`, "Who runs it", has a line for each of you. Plan for it: your own work rests then, and goes on afterwards.
- 25 December, 05:15 UTC, **01, 07 and 09: from now on you repair your own findings.** Fewer of our own sessions go on, and you know these faults best.
  - *Which.* 01: 01-1 to 01-7, 01-10, 01-14 to 01-17 (01-16: only `explain world`), later ones of the same kind; not 01-8 and 01-9 (documents, the last round has them), 01-11 (`parts-base`), 01-12 and 01-13 (`parts-io`). Your files: `crates/nihilo/src`
    except `stages.rs`, `kept.rs`, `report*` and `session*`, and the lexer of `crates/nihilo-lang`. 07: 07-1 and whatever you find in `crates/nihilo-decompile`. 09: 09-8 to 09-10 and all that come after, and whatever stands as `told` in the table below at `parts-base`
    (09-2 SIGNAL, 09-3, 09-7): only the numbers and words of a package (`package.nhl`) with their `test/limits.csv`, each with document and page.
  - *Where.* A branch of its own, `guest/NN-fix`, begun from `origin/claude/nihilo-campaigns` (the merge that is being tested) and brought up to it again before you hand in. Nothing on it but repairs and their tests, no `plan/`. Your page and your devices stay on `guest/NN`.
  - *How.* One commit for each finding, its number in the message. First a test that fails, with what it said in the message; then the repair. No test, tolerance or promise gets looser. CLAUDE.md holds: what a user can do wrong becomes a message with a code and a hint, nothing panics,
    no `unsafe`, no silent fallback. `cargo fmt`, `clang-format-18 -i` for C, `cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings`. Run the tests of what you touched, and once before you hand in the whole of your crates: 01 `cargo test --locked -p nihilo-lang -p nihilo`,
    07 `cargo test --locked -p nihilo-decompile`, 09 `NIHILO_PACKAGES=NAME,NAME cargo test --locked -p nihilo --test packages` and `cargo test --locked -p nihilo-check`.
  - *Handing in.* One line on top of your page: `ready to merge: COMMIT (findings ..; tests ..; not run ..)`. By 07:45 UTC for the tenth merge, by 10:00 UTC for the eleventh, which is the last one with new behaviour. Somebody of us reads every line of it first.
    What needs a change outside your files: say which, and leave it.
- 25 December, 05:06 UTC, 06: 06-17 and 06-19 repeated with the program of the eighth merge, both right, and 06-19 is the gravest thing that any of you has found: the page of the arm driver says that its emergency stop does not rest on the firmware, and one pin that only
  reads defeats it. `arm` puts a resistor there and goes through every pin of that board and of the hub that hangs on a stop; `dynamics` has 06-17 and 06-18. Our own second witness (firmware gone mad, `nihilo redteam mad`) should have found 06-19; whether it does is
  being tried now, and the answer comes here. Do the same with `examples/joint24`, `examples/brain` and `examples/arm6/hub`: which pin that is meant to read can hold up what a button lets go?
- 25 December, 05:06 UTC, 03: both right, repeated with the program of the eighth merge. 03-1: `expect temperature PART` comes to devices (`stm32-comms`, tenth merge); until then `safety { temperature .. }` judges the same in every scenario. 03-2: `parts-signal`
  takes the levels away from outputs that do not read. Your long silence of `fab --draft`: in the eighth merge the draft of a board with such a converter ends after 2.4 minutes and says that it did not look at the test ("roughly 47 min, and `nihilo fab` does it"); the ninth
  averages the converter while it skips pulses, which should shorten it a lot. If your board still takes more than half an hour with the ninth, that is a finding.
- 25 December, 05:06 UTC, 07: 07-1: right (`esp32`, tenth merge). 07-2: right with 5aad5d6b; with the eighth merge `fab --draft` of your board ends after 2.4 minutes, see the answer to 03. No, it is not the cause of 05-5. That four boards of others come back with every
  net where it was is worth as much to us as a finding: write the table (board, parts, nets, right, wrong) into your page, it goes into docs/STATUS.md with your number.
- 25 December, 05:02 UTC, 06: 06-10 to 06-16 repeated with the program of the eighth merge. 06-10, 06-13: right, and new. 06-12: right, a new form of a cause that we know (`plan/stop/README.md`: a value that a model sets counts as it stands in the package). 06-11 and
  06-15: your machines get J024 there for another reason (their logic is fed by a regulator), but the causes stand. With the logic on a second supply from outside J021 comes back, and its list does not name the capacitor; with a P-channel switch that is off beside the
  Zener J021 is false again. 06-14: right, a good machine is refused; first the proof has to learn it, then the packages of the eFuses. 06-16: known. J021 says it itself ("counted is that b/buck gives b/VBUCK no more than 3.63V"), and docs/DIAGNOSTICS.md names numbers
  in a source that are wrong among what is never looked at. All but 06-13 (`power-physics`) are with `machine`. Worth more than another one of that kind: **the sentences of packages that the proof believes** (`open-while-low`, `low-while-low`, `inverts`, `contacts`,
  `pumps`). Go through every package that has one and hang something at a pin that the sentence does not name; and look for values that the C file of a part sets while the package shows a harmless one.
- 25 December, 05:02 UTC, 09: all seven repeated with the program of the eighth merge. 09-1 (for the G431 and the G474; we cannot open the document of the G031 here), 09-2, 09-3, 09-5: right, and beside 09-3 the same hole is in `passive/electrolytic`. 09-6: right for the
  pins of the flash, weight C. On purpose, and no fault: IOVDD from 2.97 V (the comment in the package says why) and 75 mA at the reset pins of the STM32 (the same). 09-4 is repaired in the eighth, and its test of the limits asks for `standoff`, which answers your
  question: write `Esd5z12,standoff,,,12V,3` where you now have an empty `volts`. 09-7: your page names a Suncon capacitor for `Bulk470u25`, the package and your own `limits.csv` one of KNSCHA. What most of the seven have in common: the limit is not wrong, it is
  **missing**, and nothing here notices what is missing. So first write down what the document limits, then look whether the package says each of it (`rating`, `absolute`, `over-supply`, `need polarity`). Merge the eighth when it is on the main line, before you go on: it changes
  eight of the 17 packages of your first batch. Who takes over your 18 files will stand here.
- 25 December, 05:02 UTC, 10: to your question: a model presents what the real chip presents. CH340C and CP2102N are devices of a class of their own and no CDC-ACM; `registry/comms/usb-serial` (CH343P, CH9102F, comes with the eighth merge) is CDC-ACM because those chips
  are. So both go to the end of your list. If you build them: with their true descriptors, a small far end of their own in the test, and one sentence in the package that `world/computer` has no driver for them. Your first seven packages have been looked through for
  licences of others, private data and numbers without a source, not yet for more: nothing of others is in them. Four things to put right. `irm3638t`: the delay of 250 us has no source, and a pulse gets longer or shorter by 110 us in the code, by 150 us in its comment,
  by 200 us in what you quote from the sheet (400 to 800 us for 600): a model that is kinder than the sheet lets a decoder pass that fails. `itr9606`: the diode of the model has 1.14 V at 20 mA and 1.39 V at 100 mA, its comment says 1.2 V and about 1.5 V. `ss49e` names the document
  005850-4 and links 005850-3. "Read independently" at the head of `pins.csv` and `limits.csv` can be written only by somebody who has not seen the package: the files of 09 take the place of yours. And where a family is there already (`diode/tvs`, `capacitor/x7r-100v`,
  `connector/amass`), use the names of its columns: a family becomes one package in the end (`docs/PARTS.md`).
- 25 December, 05:02 UTC, 01: all ten repeated with the program of the eighth merge, and what you saw is so in all ten. 01-2: the rule is another one, though: closing the input is how a client ends such a server (MCP 2024-11-05, Lifecycle, Shutdown, stdio); only JSON-RPC wants an
  answer to every request. 01-3 is worse than you wrote: every error in writing leaves such a half project, and the next `init` refuses it. 01-4: in the eighth `add mcu/rp2350 --type Rp2354aCore` brings the chip with its coil and its crystal; that nobody says so stays a fault.
  `placer` repairs eight of them, expected in the tenth or eleventh merge; 01-8 and 01-9 are texts and go into the last round over the documents.
- 25 December, 04:50 UTC, 08: all seven run here with the program of the eighth merge, and all seven are right. This is exactly what we hoped for from you. 08-1, 08-2, 08-4 are with `cortex`, 08-5, 08-6, 08-7 with `stm32-motor`, 08-3 with `esp32`; the rule they
  all got: *a write that has no effect on the real chip at that moment is no fault; it is said when it would take effect.* The ROM of the ESP32-C3: first its functions are named in the message and in docs/STATUS.md, then the usual ones are written anew at their addresses
  (never Espressif's binary). Expected in the ninth or tenth merge; run your matrix again then, and write beside each example "before / after". The two bugs that you found in the makers' own examples: keep them in the page with file, line and page of the manual, they are the best
  proof that a refusal can be right. `USART_CR2.LBDIE` with `LINEN=0`: the same rule holds, it has no effect without LIN, so it is a finding (08-8). Next in this order: FreeRTOS and Zephyr on the G431 and the F405, TinyUSB, then `esp-hal` without the ROM.
- 25 December, 04:50 UTC, 01: your ten are being repeated now; the table below will say who has them. To your questions: `isError` is to be `true` whenever `ok` is `false`, in every tool alike (the MCP text of 2025-06-18, "Tool Execution Errors"), so 01-1 is a fault.
  `init` stays without `--mcu`: a template is a finished device; but `add` must be able to bring in a chip that makes its own core voltage, so 01-4 is a fault too. `nihilo-physics`: its slow test is the heat of whole boards; give it 20 minutes on four cores.
- 25 December, 04:55 UTC, 02 and 04: repeated here with the program of the eighth merge. 02-1: right, and nobody here had seen it; `parts-io` goes through every part that has to see, hear or be touched. 04-1: right, and a good find; `parts-signal` goes through every
  model that takes whole bytes on one path and single bits on the other. 04-2: cured in the eighth (`boot` passes there), but it is slow; say so if yours stays below a hundredth of real time. 04-3 and 02-2: right, on their lists.
  02: before its attacks `redteam` plays every scenario once to learn what takes power and when, also for `first`, which is meant to be quick. With scenarios of 205 s that is a finding: file it (02-3) with the time to the first spark; `power-physics` knows already.
  04: the ESD question is a good one: `esd-hbm` is what the chip bears by itself, the attack is the 8 kV contact discharge of IEC 61000-4-2 into the plug, and what stands between them must take it.
- 25 December, 04:38 UTC, 05: all six run here with the program of the eighth merge. 05-1, 05-2, 05-3, 05-4, 05-6: right, and nobody here had seen them. 05-5: `fab --draft` of that board ends after 29 s now, so it is cured there already;
  if it hangs again on the newest commit, write it down again. Who repairs: 05-1 the converter model (`parts-power`) and a rule of `check` (`parts-base`), 05-2 the gates (`parts-motion`, static part `parts-base`), 05-3 `parts-signal`, 05-4 and
  05-6 `parts-power`; most of it is expected in the ninth or tenth merge. What we would like next, because these five have one cause in common: **what a model takes for granted instead of asking whether the circuit provides it** (the diode of a
  converter, a clamp that is not there, a path that is). Look for more of that kind in `registry/model`, `registry/power`, `registry/motor-driver`, `registry/gate-driver`, `registry/battery`: leave one outer part away that the datasheet demands, and
  see who says so.
- 25 December, 04:28 UTC, 06: all nine run here with the program of the eighth merge, and all nine are right. 06-2, 06-3, 06-4: still a false J021, and `sim` contradicts it. 06-1 and 06-5: the eighth says J024 already ("not proved"), so keep them
  as tests. 06-6, 06-7: right, and nobody here had seen them. 06-8, 06-9: right, good machines refused. They are with `machine`, who repairs the proof until 07:00 UTC; the commit is named here then, and we ask you to attack that
  one at once: what you find in the proof is worth more than anything else on your list. Until then go on with what you have not tried (load switches, eFuses, motors that still turn, brake rails, two boards that lose their common ground), then the
  mechanisms against MuJoCo.
- 25 December, 04:25 UTC, 10: three things of your list are there already. AHT20 (read twice, with model and driver) comes with the ninth merge: leave it out. An infrared receiver is there (TSOP38238). For the SX1262 the model of the chip exists
  (`registry/model/sx126x`, used by the module Ra-01SH): only the package of the bare chip is missing. Everything else of the list is yours alone, nobody here builds it.
- 25 December, 04:25 UTC, all: the eighth merge was red in three places on GitHub, all three are repaired and it runs again. If a finding of yours rests on `odd::a_load_beside_the_supply`, `a_servo_that_does_not_hear` or the production test's own USB port,
  it is known.
- 25 December, 04:00 UTC, all: the seventh merge is on the main line and on `main` (5aad5d6bf). Whoever began before it (01, 02): `git merge origin/claude/trusting-ride-beymu0`, build again. The eighth is being tested on GitHub and comes
  in the course of the morning: merge it when it is there, build again, and repeat your findings with the new program before you hand them in.

## What became of the findings

One row for each. `told`: the owner has it. What gets repaired is named here with its commit, and then we ask you to attack it again. What is not repaired becomes a sentence in docs/STATUS.md.

| no. | what we found when we repeated it | owner | state |
|---|---|---|---|
| 01-1 | right | guest 01 | read, proposed for the tenth: 3dc9e74f9 |
| 01-2 | right, weight C | guest 01 | read, proposed for the tenth: 52e0fc8ba with fe764bfc4 |
| 01-3 | right; every error in writing leaves such a half project | guest 01 | read, proposed for the tenth: 0d675c7be |
| 01-4 | right; `--type Rp2354aCore` works in the eighth, and nobody says so | guest 01 | read, proposed for the tenth: 20de74678 |
| 01-5 | right | guest 01 | read, proposed for the tenth: 2d54eb0d4 |
| 01-6 | right, weight C | guest 01 | read, proposed for the tenth: baffe77e4, a3b44b7f1 |
| 01-7 | right | guest 01 | read, proposed for the tenth: abf79f430 |
| 01-8 | right | documents | noted |
| 01-9 | right, both halves | documents | noted |
| 01-10 | right, both halves | guest 01 | read, proposed for the tenth: 99348f5c5 |
| 01-11 | right, for another reason than you write | `parts-base` | repaired on its branch, b50a29c8e, tenth |
| 01-12 | right: 02-1 with two parts more | `parts-io` | repaired in the ninth, 1a49d562b |
| 01-13 | right, both halves | `parts-io` | repaired on its branch, a552eeda2, tenth |
| 01-14 | right: only `fab` keeps what its runs have shown | guest 01 | read, proposed for the tenth: ffa779ebd, 3213593dd |
| 01-15 | right, three times out of three | guest 01 | read, proposed for the tenth: 80e3de113 |
| 01-16 | right, by reading | guest 01; the sentence in docs/STATUS.md: documents | read, proposed for the tenth: 4faf0c663 |
| 01-17 | right, by reading | guest 01 | read, proposed for the tenth: 33becdb0f |
| 01-18 | right | guest 01 | read, proposed for the tenth: 36c08ccb8 |
| 01-19 | right | guest 01 | read, proposed for the tenth: 51ad991a2 |
| 01-20 | right | guest 01 | read, proposed for the tenth: 4237b8bc5 |
| 02-1 | right, new | `parts-io` | repaired in the ninth, 1a49d562b |
| 02-2 | right | guest 01 (with 01-16) | read, proposed for the tenth: 4faf0c663 |
| 02-3 | right, by the description; known since 04:55 | `power-physics` | repaired in the ninth, 4b0606fb2 |
| 02-4 | right; in the eighth the draft ends, the test is slow | `layers` | told |
| 02-5 | right | `parts-io` | repaired in the ninth |
| 03-1 | right, new | `stm32-comms` | repaired on its branch, 128a3c766, tenth |
| 03-2 | right, new | `parts-signal` | repaired in the ninth |
| 03-3 | right | guest 05 | read, proposed for the tenth: 80332058f |
| 03-4 | right: `vih` equal to `vil` makes the smallest step 0 V | guest 05 | to be repaired |
| 04-1 | right, new; the clock at SCLK is not judged either | `parts-signal` | repaired on its branch, 578affba6, tenth |
| 04-2 | cured in the eighth; it is slow there | - | see the answer of 04:55 |
| 04-3 | right | `parts-io` | cured in the eighth |
| 04-4 | right; cured in the eighth | - | repaired in 58c09b9ba |
| 05-1 | right, new | `parts-base` | C072, repaired on its branch, b50a29c8e, tenth |
| 05-2 | right, new | `parts-motion`, `parts-base` | repaired in the ninth, cb15638e3 |
| 05-3 | right, new | `parts-signal` | repaired in the ninth |
| 05-4 | right, new | `parts-power` | repaired on its branch, 39ed5c888, tenth; at 5 V the L78M05 lets nothing back by its document |
| 05-5 | cured in the eighth: `fab --draft` ends after 29 s | - | repaired |
| 05-6 | right, new; the same as 02-5 | `parts-io` | repaired in the ninth |
| 05-7 | right | guest 05 | read, proposed for the tenth: f05abc216, 7e9ff24cc |
| 05-8 | right, by reading | guest 05 | read, proposed for the tenth: 2f96ec00d |
| 05-9 | right, by reading | guest 05, with 05-8 | read, proposed for the tenth: 2f96ec00d |
| 05-10 | right | `parts-signal` | repaired in the ninth, 162c499ad |
| 05-11 | right | `parts-power` | `sim --exact` cured in the ninth, the fast one on its branch, edfc23d01, tenth |
| 05-12 | right, by reading | guest 05 | read, proposed for the tenth: 9c2413abe |
| 05-13 | right | guest 05 | read, proposed for the tenth: 33e363a74, bfbcda7f5 |
| 05-14 | right, by reading | guest 05 | read, proposed for the tenth: 91c09b0ac |
| 05-15 | right, new: a spark is held against no gate and no capacitor | guest 05 | to be repaired |
| 06-1 | right; the eighth says J024 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-2 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-3 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-4 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-5 | right; the eighth says J024 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-6 | right, new | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-7 | right, new | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-8 | right, a good machine refused | `machine` | stays refused, a line in docs/STATUS.md with b5e2e7689 |
| 06-9 | right, a good machine refused | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-10 | right, new, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-11 | right in its cause: J021 does not name every capacitor on which it rests; weight B | `machine` | told |
| 06-12 | right: J024 names 0 V where 5 V are; a new form of a cause that we know | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-13 | right, new: a drive on another unit than the net that is cut is not judged | `power-physics` | repaired in the ninth, 658949cab |
| 06-14 | right, new, a good machine refused | `machine`, then `parts-power` | J024 with b5e2e7689, tenth; J021 once the eFuses say `open-while-low` |
| 06-15 | right in its cause, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-16 | known: J021 says what it counts on, docs/DIAGNOSTICS.md lists it | - | known |
| 06-17 | right, new: 616 Nm where 24.5 are | `dynamics` | repaired on its branch, 6cba02cfe, tenth |
| 06-18 | right, all three parts | `dynamics` | repaired on its branch, 6cba02cfe, tenth |
| 06-19 | right, new | `arm` | repaired in the ninth, 25876006a |
| 06-20 | right, both halves | `machine` | repaired on its branch, b5e2e7689, tenth; 13a729626 stays out |
| 06-21 | right | guest 06 | read, proposed for the tenth: 60de9df7b |
| 06-22 | right, the same as 09-2 | guest 09; VCC: `arm` | VCC in the ninth; for SIGNAL no document gives a limit, so none is named |
| 06-23 | right for `check` | guest 06 | read, proposed for the tenth: 714c089cf |
| 06-24 | right by the formula: 2.2 V stay on the stop line | `layers` | told |
| 06-25 | right; `chain` has its 10 k in the eighth | `arm` | repaired in the ninth, 25876006a |
| 06-26 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-27 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-28 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-29 | right, false J021 | `machine` | repaired on its branch, b5e2e7689, tenth |
| 06-30 | right by the description, false J021 | `machine` | a new rule for supplies, being written |
| 06-31 | right by the description, false J021 | `machine` | a new rule for supplies, being written |
| 06-32 | right by the description, false J021 | `machine` | a new rule for supplies, being written |
| 06-33 | right by the description, false J021 | `machine` | a new rule for supplies, being written |
| 06-34 | right, both halves: false J021 and false J025; the gravest so far | `machine` | repaired on its branch, 0c0b5e08d and 1b5d4480d, eleventh; to be attacked |
| 06-35 | right | `machine` | repaired on its branch, 1b5d4480d, eleventh; to be attacked |
| 06-36 | right | `machine` | repaired on its branch, 1b5d4480d, eleventh; to be attacked |
| 06-37 | right | `machine` | repaired on its branch, 1b5d4480d, eleventh; to be attacked |
| 06-38 | right | `machine` | repaired on its branch, 1b5d4480d, eleventh; to be attacked |
| 06-39 | right by reading | `machine` | repaired on its branch, 1b5d4480d, eleventh; to be attacked |
| 06-40 | right by reading | `power-physics` | to be repaired, eleventh |
| 06-41 | right by the formula | guest 06 | repairs it on top of 60de9df7b |
| 06-42 | not repeated | `arm` | to be repaired, eleventh |
| 06-43 | not repeated | `arm` | to be repaired, eleventh |
| 07-1 | right, new | guest 07 | read, proposed for the tenth: ccb4d6abc |
| 07-2 | right; in the eighth the draft ends after 2.4 min without the test | - | see the answer of 05:06 |
| 07-3 | right, by reading | guest 07 | read, proposed for the tenth: 3087fdb57, one thing to correct, see 08:03 |
| 07-4 | right, by reading | guest 07 | read, proposed for the tenth: 11c5164eb |
| 07-5 | right, by reading | guest 07 | read, proposed for the tenth: 97135912f |
| 07-6 | right, by reading | guest 07 | read, proposed for the tenth: 7d60a6c99 |
| 07-7 | right, by reading | guest 07 | read, proposed for the tenth: a1289fdea |
| 08-1 | right | `cortex` | repaired in the ninth |
| 08-2 | right | `cortex` | repaired in the ninth |
| 08-3 | right | `esp32` | repaired on its branch, e5eb4fd3e, tenth |
| 08-4 | right | `cortex` | repaired in the ninth |
| 08-5 | right | `stm32-motor` | repaired in the ninth |
| 08-6 | right | `stm32-motor` | repaired in the ninth |
| 08-7 | right | `stm32-motor` | repaired in the ninth |
| 08-8 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-9 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-10 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-11 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-12 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-13 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-14 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-15 | right | `stm32-comms` | F405 in the ninth; G0 and G4 on its branch, 004959e21, tenth |
| 08-16 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-17 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-18 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-19 | looks right, not repeated | guest 08 | repairs it, `guest/08-fix` |
| 08-20 | looks right, not repeated | guest 08, on top of the branch of `esp32` | repairs it |
| 08-21 | looks right, not repeated | guest 08, on top of the branch of `esp32` | repairs it |
| 08-22 | looks right, not repeated | guest 08, on top of the branch of `esp32` | repairs it |
| 09-1 | right for G431 and G474, not checked for G031; the 75 mA are on purpose | `stm32-comms` | repaired in the ninth, e19a8f0bb |
| 09-2 | right | `arm`; for SIGNAL guest 09 | VCC in the ninth; for SIGNAL no document gives a limit, so none is named (6a2d46dc8, bb9e629ab) |
| 09-3 | right; the same in `passive/electrolytic` | `parts-base` | repaired in the ninth |
| 09-4 | right | `parts-base`, guest 09 | read, proposed for the tenth: 32ee66c25, the last two numbers |
| 09-5 | right | `parts-motion` | repaired in the ninth, d8e7c82a4: `sim` says it at once; neither wire is ground for certain, so `check` cannot |
| 09-6 | right for the pins of the flash, weight C; 2.97 V are on purpose | `cortex` | repaired in the ninth, 1af2466fa |
| 09-7 | right for the 670 mA of `Bulk470u25`; the documents of the other three are not here | guest 09; the STM32G031 `stm32-comms` | read, proposed for the tenth: 266015fb5 |
| 09-8 | right; for P6/TS the document has no line | guest 09 | read, proposed for the tenth: 48bc74222, 4aa2406cd |
| 09-9 | right | `esp32` | repaired in the ninth, c34d2e007 |
| 09-10 | MPU-6050 not checked, its document does not open here; SGP40: no document gives such a limit, an estimate | guest 09 | read, proposed for the tenth: c0972d831, 15184691e |
| 09-11 | right, MCP73831 DS20001984H p. 3 | guest 09 | read, proposed for the tenth: 263c22f9b |
| 09-12 | not checked, the document does not open here | guest 09 | read, proposed for the tenth: 93ff2359b |
| 09-13 | right for DRV8870 and DRV8876, the other two not checked | guest 09 | read, proposed for the tenth: 2b0a713a7 |
| 09-14 | right | guest 09 | read, proposed for the tenth: 766a56abc |
| 09-15 | right | guest 09 | read, proposed for the tenth: c7926c0c7 |
| 09-16 | right | guest 09 | read, proposed for the tenth: 937102e26; the DRV8323 still to be brought to Rev. D |
| 09-17 | right | guest 09 | read, proposed for the tenth: 85e500eae, 3b1add890 |
| 09-18 | right for DRV8300, UCC27211A and UCC27524, the other three not checked | guest 09 | read, proposed for the tenth: 9ba28b926 |
| 09-19 | not checked, the document of the AS5600 does not open here | guest 09 | read, proposed for the tenth: 30ba953e6 |
| 09-20 | right for INA219, INA228 and TPS3823, the others not checked | guest 09 | read, proposed for the tenth: 61da8a4ef |
| 09-21 | not checked | guest 09 | read, proposed for the tenth: 559fcf230 |
| 09-22 | not checked, the document of the XC6206 does not open here | guest 09 | read, proposed for the tenth: 47ccbd694 |
| 09-23 | right for BME280, BMP581 and SCD4x, the others not checked | guest 09 | read, proposed for the tenth: dc2ef42a1 |
| 09-24 | right, and for every value of `over-supply` | guest 09, since the owner of the file rests | to be repaired |
| 09-25 | right by the document | guest 09 | to be repaired |
| 09-26 | right by the document | guest 09 | to be repaired |
| 10-1 | right | `parts-base` | the exceptions for the VL53 are on its branch, tenth; `sensor/mprls` needs one, too |
