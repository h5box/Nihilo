# Where the time of the loop goes

Measured on 24 December 2026, branch `nihilo-arm` at `93da47ec`, a release with debug information, on four cores that
others used as well (load 5 to 16). Even the processor time (CPU) of the same run moves by up to 31 % there, so what is
compared below ran in turns, was counted, or differs by far more. "Again" means: nothing changed. Line numbers are those
of that commit. The patches of then, `attacks.patch` (1, 2, 3, 7, 8) and `supplies.patch` (5), are in the tree now. Both
also applied to `nihilo-arm` at `b65a7100` and `nihilo-joint` at `bcb98f22`; on `nihilo-runtime` at `7b427e36` one hunk
each of `fab.rs`, `redteam/mod.rs` and `plan.rs` does not.

| Device, command | wall s | CPU s | clang | simulating | the program itself |
|---|---|---|---|---|---|
| arm-driver, sentinel: `check` | 0.6, 0.1 | 0.5, 0.05 | – | – | all |
| arm-driver `sim` | 24.6 | 56.2 | 27 %, 109 calls | 71 %, 41.3 s simulated | 2 % |
| arm-driver, sentinel: `sim` again | 0.7, 0.2 | 0.6, 0.1 | – | kept | all |
| arm-driver `redteam`, before the first attack | 83 | 89 | – | all, 117 s simulated | – |
| arm-driver `redteam`, all 573 (from a sample of 64) | – | 4040 | – | all, 4600 s simulated | – |
| arm-driver, sentinel: `fab --draft` | 32.7, 10.8 | 68.8, 13.0 | – | – | all: places and tracks |
| arm-driver `fab`, layout known, ends at rule P003 | 79.8 | 76.9 | – | 71 % | 29 % |
| arm-driver `fab` again | 60 | 70 | – | 68 % | 32 % |
| sentinel `sim` | 17.9 | 19.0 | 70 %, 76 calls | 28 % | 2 % |
| sentinel `redteam`, 286 attacks | 39.4 | 53.3 | 1 % | 97 %, 1202 s simulated | 2 % |
| sentinel `fab`, layout known | 290 | 363 | 14 %, 345 calls | 79 % | 7 % |
| sentinel `fab` again | 176 | 234 | – | 89 % | 11 % |
| lever, boards `hub`, `tip`: `sim` | 10.1, 1.5 | 12.9, 2.0 | 95 %, 80 %; 52, 29 calls | the rest | – |
| `hub`, `tip`: `redteam`, 182 and 128 attacks | 12.5, 13.4 | 17.7, 33.9 | 3 %, 1 % | the rest, 257 and 113 s simulated | 2 %, 1 % |
| `hub`, `tip`: `fab`, layout known | 19.8, 119 | 37.0, 152 | 66 %, 22 %; 210, 219 calls | 22 %, 74 % | 12 %, 4 % |
| both: `check` and `sim` again 0.1 s each, `fab --draft` | 3.5, 2.1 | 6.3, 5.0 | – | – | all |
| lever, the whole machine: `sim`, and again | 11.3, 0.9 | 18.8, 1.1 | 90 %, 89 calls; none | 4 s simulated, not kept | – |

clang is counted from a log of its calls, simulating is what is left beside the program. lever ran with releases of the
main line (boards) and of the branch for machines (the whole). A second of the device costs 0.76 s of a processor on
arm-driver and 0.04 s on sentinel, whose loop ends in `hal_idle()`. Inside the simulation of arm-driver: the supplies
48 % (13.3 million solutions, 3.5 million plans in 41 s), the processor that polls 27 to 30 % (busy 99.3 % of its time,
2.5 million reads of system registers per second), the servo wire 9 %, the SENSE lines 3.6 %, all other models 2.7 %,
talk between processes 0.5 %, snapshots nothing.

## The wastes, the biggest first

With the patches the first `redteam` of arm-driver should come from about 18 to about 9 minutes of four free cores
(computed from 1, 5 and 7), and after a change that is none of the circuit nothing is attacked again (measured on
sentinel). `fab` again comes from 234 to 15 s CPU on sentinel and from 70 to 19 s on arm-driver (measured).

**1. The same circuit is attacked up to five times.** `crates/nihilo-lab/src/redteam/lists.rs:178`, judged at
`redteam/mod.rs:85`. A crossed wire is a source of so many volts at a contact; from which net it comes stands in its
name and nowhere else. arm-driver has five nets of 12 V and three of 5 V: 213 of these wires are 72 different ones, 573
attacks are 432. They are the dearest attacks, 12.75 s CPU each in the sample against 2 to 7 s for the others. *Do:*
judge what differs in more than the name, report every name. *Patched.* *Gain:* 141 x 12.75 s = 1800 of 4040 s CPU, 45 %
of `redteam` on arm-driver; on sentinel 12 of 286 attacks. *Could go wrong:* attacks whose random moments follow from
the name; these are drawn when the list is made and are part of what is compared. On sentinel all 286 results and
findings are as before. *Test:* `one_circuit_is_attacked_once`: two names of one circuit give what each gives alone.

**2. What an attack showed is kept only with all others, and under the places in the source.**
`crates/nihilo/src/stages.rs:166-171`. One comment line more, another outline of the board or an interruption, and every
attack runs again: on sentinel 43.4 s wall, 56.6 s CPU for a comment line. *Do:* keep each attack when it is over, under
what it follows from; keep whose place a finding points to instead of the place. *Patched:* 0.1 s after the comment
line, findings at the new lines; interrupted after 145 results it needs 22.6 s for the rest, and the report is that of a
run in one go. *Gain:* on arm-driver all of `redteam`, some 17 min of four free cores, for each change that is none of
the circuit. *Could go wrong:* a key that leaves out something an attack reads. It leaves out board, case, search and
notes, and no code of the attacks reads these. A finding that points at anything but a part would lose its place; today
all point at parts (`redteam/explain.rs`). *Test:* `nobody_waits_for_an_attack_twice`, against a run without a store.

**3. The plan of the test and what it finds are never kept.** `crates/nihilo/src/fab.rs:155,170`,
`crates/nihilo-lab/src/plan.rs:37,102`. In sentinel's second `fab` they take 148 of 176 s wall and 175 of 234 s CPU,
much of it on one core (lever's `tip`: most of 86 s wall): a single session looks at all candidates (36 s wall, 39 s
CPU), and 114 boards with a fault run up to three times (11.5 s CPU for a first look, 65.7 s for 44 of them, 20.0 s for
`coverage`). In the first `fab` clang makes a program for each of them: 52 s CPU, 42 of it for `wires.c`. *Do:* keep
both like the attacks. *Patched:* `fab` again takes 15 s CPU instead of 234, and 12 after a comment line. The package is
that of the old program byte for byte, but for the line numbers and the sum of the attacks' simulated seconds. 13 of the
15 s are the eyes on the page, drawn on one thread (`crates/nihilo/src/view/waves.rs:268`): several nets could be drawn
side by side. *Left:* a change of the circuit still pays all of it. Four sessions could ask the candidates, `coverage`
could take over what `test_plan` has judged, and the numbers of a faulty board could be data instead of C. *Could go
wrong:* the same as in 2; here board and firmware belong to the key. *Test:* `from_nothing_to_an_order_and_back` makes
the package twice, with a comment between.

**4. Between two steps of the supplies all networks are planned again and again.**
`crates/nihilo-native/rt/circuit.c:6573-6578` (`run_supply`, `publish`): a supply that moves is told to the others in
stairs as high as the error band, and each stair plans every network at it anew, those at rest too. Ordinary runs have a
stair in four to eight steps. The exact run of `miswire stop.P1 to LOGIC without supply` has 4.74 million stairs in
375 000 steps, and 44.7 million plans in 1.05 simulated seconds; these are 70 % of its 26 to 36 s CPU. *Gain:* exact
runs of crossed wires are 972 of 4040 s CPU of arm-driver's `redteam`, 324 of 2240 s after 1; up to 70 % of that if all
are like this one. *Do:* tell a network at rest the slope instead of stairs, or plan it when somebody asks. *Not tried:*
it is the heart of the solver. *Could go wrong:* the moment at which a net crosses a level. *Test:* the referees that
are there, and stairs per step as `a_supply_between_two_others` counts solutions.

**5. A supply net without a capacitor joins the supplies at run time.** `crates/nihilo-native/src/circuit/plan.rs:419`.
LOGIC of arm-driver lies between a diode and 22 ohm; its network and the supplies hand their voltages to each other, 3.5
solutions a step. *Patched* (`supplies.patch`): joined from the start 1.6 solutions a step. All 15 scenarios take 36.1 s CPU
instead of 42.3 s (-15 %, twice each, in turns). One crossed wire with its set-up needs 13.4 million solutions instead
of 42.3, for the same 5.0 million steps of the supplies; its exact run, where plans take the time (4), is not faster.
For `redteam` as a whole the gain is computed, not measured: the sample of 64 attacks took 645 s CPU with the patches
and 554 s without, at another load, and that alone moves a run by up to 31 %. Boards without such a net: nothing. *Could
go wrong:* other rounding: angles differ by 0.001 degrees, the peak of a supply by 0.2 %, no verdict of 15 scenarios and
64 attacks. *Test:* `a_supply_in_between` against ngspice in both fidelities, and `a_supply_between_two_others`: with
the plan as it was the solver is called 24 607 times, with 100 nF at the net 6157 times, and the test fails.

**6. A program that waits runs at full speed.** `examples/arm-driver/fw/main.c:86` polls without a sleep, and the
simulator follows it through 160 million clocks a second; what skips idle loops never begins, because each turn writes
to a register (`crates/nihilo-native/rt/interp.c:187,192`). That is 27 to 30 % of the simulation of arm-driver. *Do:*
`hal_idle()` in the example, and a hint of `check` for a loop without one. *Tried:* `starts` takes 4.6 s CPU instead of
5.1 (twice each, in turns): 10 %, not 30, since the loop still turns at every byte and every millisecond. *Gain:* about
400 of the 4040 s CPU of `redteam`. *Goes wrong:* `shorted` then misses `volts VSERVO 0V..1V`, because it sees
-308.6 pV. That range should have room for rounding (`crates/nihilo-native/src/session/story.rs:241`).

**7. `redteam` prepares itself on one core.** `crates/nihilo-lab/src/redteam/mod.rs:68,243`: 83 s wall on arm-driver
before the first attack with 1.07 cores busy: a first look 28.6 s, moments that hurt 21.2 s, terminals 12 s, a second
device with a crossed cable 14.6 s, snapshots 6 s. *Do:* runs that do not follow from each other side by side.
*Patched:* the first attack begins after 56 s instead of 193 s (with 5), one run right after the other at a load of 8 to
10. Of 53 lines of the report one number differs, 556.5 for 556.7 mV, and that is 5. *Could go wrong:* a result that
depends on who is first; every run begins at a snapshot of its own, and results come in the order of the cables. *Test:*
`one_processor_or_all`, which was there.

**8. Runs with waves throw each other out of the store.** `crates/nihilo-lab/src/kept.rs:17,54,59`. `fab` keeps an exact
run as JSON, 124 to 144 MB each on arm-driver, and all runs may take 256 MB: 13 of 15 are gone before `fab` ends, and
each `fab` simulates them again: 53 s CPU on arm-driver, 19 s CPU and 17.6 s wall on sentinel. *Do:* keep numbers as in
memory, more room, and what is too large alone pushes nobody out. *Patched:* arm-driver's 15 runs take 819 MB,
sentinel's seven 403 MB, and all are found again: `fab` again needs 19 s CPU and 19 s wall instead of 70 and 60 on
arm-driver. *Could go wrong:* the disk, up to 1 GB of a kind; the waves of a still larger device should be thinned to
what the page shows. *Test:* `a_run_with_waves` (every bit comes back, half a file is none),
`what_is_of_use_stays_longest`.

*Tests run on the patched copy, all green:* of `nihilo-native` `circuit_rules` (49), `circuit_referee` (46),
`session_example` (4); of `nihilo-lab` `--lib` (111, before clippy wanted one line of `kept.rs` changed) and `redteam`
(47, `one_circuit_is_attacked_once` in a second run); `cargo clippy` on both and on `nihilo`. Without the repair
`a_supply_between_two_others` fails, as it should; the other new tests were not tried without theirs. *Without a
result:* `chain` of `nihilo`, the test of 3: not finished after 8 minutes at a load of 20.

## The search for a board

In `fab --draft` of arm-driver routing takes 42 % (13 % in the heap), placing 39 %, geometry 7 %, `hypot` 4 %, silk
screen 0.4 %, the rules 0.1 %. What more attempts bring, each from anew:

| `--effort` | 1 | 2 | 4 | 8 (usual) | 16 |
|---|---|---|---|---|---|
| arm-driver: vias, mm of tracks, CPU s | 264, 910, 11 | 263, 890, 22 | 261, 918, 41 | 258, 861, 89 | 269, 889, 178 |
| sentinel: the same | 88, 294, 2.5 | 88, 294, 4 | 87, 282, 8 | 92, 274, 17 | 89, 278, 33 |

No connection is missing, no rule complains and the size is the same at any effort. Eight attempts cost six to eight
times one and bring arm-driver 2 % fewer vias and 5 % shorter tracks, with another seed 7 % fewer vias and no shorter
tracks (274, 911, 13 against 256, 912, 75); sixteen bring nothing more. The choice also weighs unmet wishes, letters and
looks (`crates/nihilo-fab/src/layout.rs:126`), which `fab` does not say: print them before the usual effort is changed.
Until then `--effort 1` serves for drafts.

## Good as it is

- `check` takes less than a second, a second `sim` 0.2 to 0.7 s; `fab` does not search again what `--draft` found.
- Attacks begin at snapshots, 222 of arm-driver's at power-up and 351 at work, none runs from 0. Snapshots cost nothing
  one can measure, and all cores have work until 10 s before the end.
- The error band of the supplies (`rt/analog.md`): a wider one would be faster and break a promise.
- The modes of a wire (`plan_modes`): kept from plan to plan (tried) they give the same bits 2 % faster, not worth it.

## Not looked at

- joint24: at 13:54 the compiler of its own branch refused it (E020, `circle`); later states were not built. lever as a
  whole: `redteam` takes single devices only (E002), its `fab` was ended after 63 s CPU.
- The whole `redteam` of arm-driver in one go: its 4040 s come from every ninth attack, with the mean of each kind.
- `evolve`, `measure`, `view`, `decompile`, the live simulation, other machines than this one.
- Whether each attack needs both passes of its scenario, a stuck device 10 s of patience, or an attempt all its moves.
- Not a matter of time: `crates/nihilo-fab/src/layout.rs:171` says that machines round `hypot` differently, yet the
  router calls it (`layout/route/raster.rs:119`, `zone.rs:64,191`, `negotiate.rs:285`). Two machines may find two
  boards.

## What keeps the supplies of the duck awake (28 December)

`examples/duck/board`, scenario `attitude`, its first 2 s, `Fast`; work as `nh_circuit_work` counts it, in each quarter of a second once all runs.

| changed for the measurement | work in 0.25 s |
|-|-|
| nothing | 3.7e8 |
| both pull-ups of the I2C at an ideal 3.3 V | 4.2e8 |
| the controller takes the same asleep and awake | 1.1e8 |
| its load is a mean for the supplies as long as none of them is off by 0.9 mV | 2.9e8 |

- It is not the I2C but the controller itself: an interrupt wakes it every 10 us or so, 7.4 mA become 25.5 mA for 4 us, and 3.3 V move by 1.3 mV. The cluster of
  the supplies takes some 80 % of its steps for that, 790000 in 2 s. After each change it begins with a step of 30 ns and doubles it, six or seven times.
- A load that is a mean (what is owed is booked and made up for) works where the controller wakes evenly: with a regulator behind a cable each change costs 5 units
  instead of 300, the charge is right to 2 nC and no supply further than 0.74 mV from `Exact`. In the duck it sleeps now 4 us, now 20 us and more, so that the mean ends
  2300 times a second, and each end sets the filters of the battery ringing. Work there fell by 22 %, in `gripper/board` it grew by 8 to 10 %, in 25 other scenarios
  nothing changed. That is not worth 280 lines, and it is not in the program.
- A formula that begins again after a corner without small steps, with its own measure of the error, does not help. Tried on 29 December: whenever the load of a supply jumps the
  step is solved by both formulas, the damped one and the one that looks back, and what lies between them is the error (both go by charges, so the jump itself is none). The steps
  fell from 520000 to 445000 and the work rose from 2.4e9 to 2.9e9; with the first step as long as the last such one bore, 3.0e9. Counted before: steps below 0.5 us are 15 % of
  all, four in five of the others lie between 1 and 8 us, 3700 begin anew after something has switched, and one in seven is refused. That is how fast the converter and its
  filters answer. To tell the past as if the new current had always been drawn made it worse: what holds a supply behind a transistor is not known beside it. What is left is the
  cost of a step, 4000 units for all supplies of the board where only one of them has moved.
- Done 29 December: `nh_call_when()` said no in the circuit of a whole board, so a converter that had found its rest still looked at its output 400000 times a
  second. In `Fast` it calls now. The duck loses 15 % of its work by that, for its controller wakes the converter again and again.
- Done 29 December: the IP2326 of `examples/blower/grip`, whose `charges-to-the-end` took 2665 s, steps up in groups of periods with pauses at such a current. In `Fast`
  the mean of the pulses is the mean of the groups as well, and it looks once in a millisecond once the current has settled: `charges-at-1a5` takes 10 s in place of 138 s,
  the supply gives 0.7 % less, and no net of the board is off by more than 0.6 mV on the average.

## What a change costs since 29 December 2026

`view --page` on four cores, seconds on the clock. Before: main line `f0604439b`. After: the boards' branch with layouts, findings of the
rules and heat kept under what they read, and heat worked out by all processors. A development build (`opt-level = 1`); a release is faster.

| Change | sentinel before | after | arm-driver before | after |
|---|---|---|---|---|
| From nothing | 44.8 | 35.1, first page 29.6 | 1313.6 | 1138.1, first page 420.7 |
| Nothing | 8.6 | 3.4 | 159.8 | 10.1 |
| A scenario | 11.9 | 4.4 | 161.0 | 66.5 |
| A line of firmware | 18.7 | 17.3, first page 12.3 | not measured | 776.8, first page 115.2 |
| A resistor, same case | 31.4 | 11.8 | not measured | 139.5 |
| A part moved | 24.3 | 25.6 | not measured | 680.9 |

How far to trust it: each number is one run. After ran on an idle machine; before, others compiled at the lowest priority at times. In
the rows "from nothing" and "a line of firmware" the runs after found the output of clang already there, those before had to compile: some 20 s
of the difference on arm-driver and some 13 s on sentinel are no gain. So sentinel has gained nothing from nothing but its earlier first page. The main
board of the duck did not finish its first page within 4000 s before, and was stopped; nobody has measured it after.

What the time goes to now, on arm-driver:

- *Comparing the small form with the device in full*, 717 of 1138 s, and again after each change of the firmware. The page is there before it
  and says that nobody has compared yet. For this board the comparison itself says that the small form is hardly worth it (1.3 times the clock).
  Since then a form below five times the clock is not compared for a page (S054). The numbers above are from before that.
- *Laying out*, 287 s from nothing. One of four attempts looks for its last connection for 110 s after the others are done. A second way
  begun beforehand by idle processors shortens that where the first fails; the same board comes out.
- *A moved part* costs more than the first layout, 598 s: this place leaves `guard.DP` without a way, and arrangements with more room are tried.
- *Heat*, 56 s, whenever a scenario shows other currents.

The tests `joint` and `pairs` of `nihilo-fab` took 713 and 281 s one after the other on four cores. Laying out one board keeps two of them busy at
most, for the last attempt goes on alone, so both are one program now, and the joint asks for the least effort: 659 s. What is checked is the
same. More optimisation by the compiler (`opt-level = 3` for `nihilo-fab` and `nihilo-geom`) gave 9 % for 38 s more of building: not done.

### The same without a comparison of slow forms, 29 December 2026

The boards' branch at `cfe31af80`, idle machine, one run each, everything compiled anew where it says "from nothing". Both boards are left
without a comparison (S054), so what is told here is the whole wait.

| Change | arm-driver | main board of the duck |
|---|---|---|
| From nothing | 373.4 | 1368.3 |
| Nothing | 8.6 | 19.0 |
| A line of firmware | 122.6 | not measured |
| A scenario | not measured again | 149.5 |

The duck had not finished within 4000 s before. Of its 1368 s nearly 900 go into laying it out twice: the texts of the source find no room the
first time, and the second time starts from nothing.

Afterwards three wastes went that a sample of its threads showed: ways of one net were solved one after the other while processors were idle, for
work was only shared out at its beginning; the copper of each alarming way was solved twice; and the heat of a layout was worked out anew right
after it was judged. A moved part on the duck: laying out takes 1210 instead of 1512 s, and the page is the same byte for byte.

Where to go on: the board is still laid out twice where a text finds no room (duck, sentinel); "adding vias" asks the whole rule check again for
each place that it tries; one attempt of the router often goes on alone for minutes; a new build of the program simulates everything again.

### Vias without asking every rule again, and a page before the board, 1 January 2027

*Adding vias and contacts.* A rule is asked again only about what lies near the change (`drc::Judge`), and a place is looked up in areas that are
sorted beforehand (`nihilo_geom::Indexed`). The stored layouts of 33 example boards were given their vias and contacts again and came out the
same byte for byte. Development build, four cores, another test running beside before and after: main board of the duck 18.7 to 6.35 s, arm-driver 8.8
to 2.9 s, sentinel 0.45 to 0.28 s.

*Placing.* joint24, one attempt with seed 1, one thread, release build, other tests running beside: searching 32.0 to 25.3 s, improving the best 10.0 to
7.2 s. The main board of the duck, seeds 1 and 2, the same way: 40.3 to 33.5 s and 78.6 to 55.4 s.
On smaller boards (arm-driver, wheel, sentinel and others) the difference is lost in the noise. All placements are the same byte for byte; which
boards were compared stands in the message of the commit.

*The page.* `nihilo view --page` of joint24 from nothing but with the output of clang there, release build, four threads, idle machine, one run: the page with the parts
in rows after 1.3 s, and with the best routed board after 193 s (one of its connections was still missing). The run was stopped before its end, so
nobody has measured the whole. Before, nothing was to be seen after 1500 s (development build).

Where to go on: the spare attempts at placing could begin while the first routing keeps one processor busy; adding vias to joint24 still takes 29 s, and
nobody has looked why.

## What a second of a motor board is made of, 2 January 2027

`claude/trusting-ride-beymu0` at `f6fa7e8f`, fidelity `fast`, one scenario each from `crates/nihilo-native/tests/boards_speed.rs`: `comes-up` of
blower/drive, `stall` of joint24, `all_at_once` of duck/board, `reads` of busbars/reader, `starts` of arm-driver, `works` of brain. Counters in a
copy of `circuit.c`, which compute nothing and change no byte of the answers. "Plan": a cluster is set up anew from a moment on, whatever the reason.
A cluster in closed form or with modes needs no solver for that.

| Board, seconds simulated | Plans in thousands: supplies, one net in closed form, modes, steps | Calls of the solver for the supplies, thousands | Steps of the supplies refused | Cycles of a plan of the supplies, thousands | CPU s for each second |
|---|---|---|---|---|---|
| blower/drive, 0.46 | 530, 1008, 448, 14822 | 1670 | 21 % | 36 | 48 to 65 |
| joint24, 0.33 | 117, 95, 750, 670 | 408 | 22 % | 80 | 26 |
| duck/board, 0.75 | 131, 254, 150, 1827 | 355 | 12 % | 69 | 11 |
| busbars/reader, 3 | 2754, 68, 0, 24 | 7411 | 3 % | 19 | 10 |
| arm-driver, 3.5 | 132, 487, 101, 65 | 715 | 44 % | 57 | 2.8 |
| brain, 0.06 | 14, 38, 73, 18 | 32 | 6 % | 26 | 7 |

*Plans that come out as they were before are not the waste*: 0.8 % on duck/board and fewer than one in 50000 on the others. What is wasted are plans that differ by
something that nobody reads, and solvers where there is a formula. Of a second of blower/drive some 79 % go into the circuit and 21 % into parts
and firmware, of joint24 some 77 and 23 %. The 13 minutes for a second of blower/drive in `plan/tasks/steps.md` are not seen here: it is one minute
in `fast`. Nobody has looked which fidelity or machine gave them.

Where it goes, the biggest first:

- *blower/drive*: 13 of the 14.8 million steps are three nets, the outputs of the current amplifiers of the DRV8301. Each is a voltage behind a resistance, told
  366 thousand times, and a source sent its net to the solver: eleven steps for each word. Then the coil of the buck, which sits behind the 5 mohm
  in which its converter senses the current: seen as apart from the supplies, it joined them while it ran, and both were solved in turns until they agreed.
- *joint24*: the same buck, more than half of all calls of the solver. And 733 of the 750 thousand plans with modes are its feedback divider: the
  converter tells microvolts apart there, so the supply told that divider of each 50 uV, whether the converter looked or not.
- *busbars/reader*: loads and duties that change by next to nothing. The monitor in the package of the TPS26600 says a current again every 50 us that differs by 4 nA in the
  mean, and a regulator its own by 41 uA; each word begins the supplies anew at a picosecond, with some eleven steps until they are as long as before.
- *duck/board*: the lines of three servos, 1.1 million steps, and the amplifiers of two motors, 0.4 million.
- *arm-driver*: 44 % of the steps of the supplies are refused and done again. The servo line has its modes found anew with each edge, 40 thousand cycles each time.
