# What it costs to change something

On 28 December 2026 it was measured where the time of the machines goes, for the work waited for them more than for anybody's thinking.

| What | Since 26 December |
|---|---|
| CI | 69 runs of about 645 machine minutes: 24 good, 12 red, 31 stopped by the next push |
| Judging boards on GitHub | 333 machine hours, 37 runs of them ended by the limit of six hours |

More machines do not help for long: the work grows with the project. So the rule is that **a change costs what it changes**, not what there is.

## Where the time went

1. *The same simulator, compiled hundreds of times.* Each test that plays a device had a cache of its own. Of 64 processor seconds of five packages' tests 62 were
   clang; with one cache for all the second run took 1.7 s instead of 144 s, and simulated all the same.
2. *Results that belong to one build of the program.* `kept.rs` names what it keeps after the hash of the running program and throws away what others computed: a
   word changed in a web page voids every simulation, attack, fault and faulty board. Of 23 steps from one batch to the next 11 had not changed a line of the simulator.
3. *A simulator for each faulty board.* The production test builds one for every faulty board and plays it from the first moment: 764 for the board of the duck, 16
   hours. `faults` has long had sixteen in one, as switches, and begins at snapshots.
4. *Runs that stop each other.* Each push to the main line ended the run before it.

## What is done about it

| What | Who | What holds |
|---|---|---|
| What clang made is shared by all tests of a machine and stays from one run of CI to the next (`NIHILO_COMPILED`, `.github/kept.py`) | coordinator | It lies under the hash of all that went into it, so it cannot be old. Results are shared by no two tests: the first try did, and one test looked at what another had computed |
| A run on the main line is seen through; what comes meanwhile waits | coordinator | |
| Every day `main` is tested from nothing | coordinator | Nobody has to believe in what is kept |
| Results are named by the question: the simulator's image and all that was done to the session. What is no session, by the sources of the crates that compute it | power-physics | The same output, byte for byte, with old results and without; a share, drawn by lot, is computed again and compared, and a difference is an error that names it |
| Faulty boards as switches in one image, from snapshots of the good one | arm | The files of the production test are the same, byte for byte, as before |
| The long tests one by one: waiting for the clock, a browser for each, devices that are longer than they need | whoever owns them | No test, scenario or tolerance is loosened |

A machine takes over the verdicts of the boards in it, for sixty equal boards are one (docs/ARCHITECTURE.md, "The verdict of a board in its machine").

## Where the minutes of a judgement go

`NIHILO_TIMES=1` before any command tells it at the end: each piece of work by its name, how many processors had a job, and the jobs that took most. What follows was found
with it and with counted work on 1 January 2027, on four cores.

| What | Before | Now | Why |
|---|---|---|---|
| `sim` of `examples/busbars`, 62 boards, from nothing | hours, nobody has waited | 4 min 52 s | Each board in its small form, compared with the board in full; 60 equal modules are compared once |
| The same with nothing changed | the same minutes again | 5 s | An answer of more than a megabyte was not kept and nobody said so. Every reading of some dozen boards is longer |
| A board with a transistor that sleeps | 100 questions a second | 27 in 1.3 s with all others | The looks at its heat are one request |
| Whether a draft plays the faulty boards of the factory's test | by the clock of this machine | by counted work | `blower/grip` lay between 60 and 95 s with the limit at 60: two machines drew different boards |
| The package of `lever/tip` once prices have changed | 14 s | 2.7 s, from nothing 92 s | Attacks, the test of finished boards and the heat hung on what a part costs and who sells it. `--test changed` holds the two packages against each other, byte for byte |
| When a board that failed says so again | in the order of the list | first of all | `kept/order.rs`: what failed, what came near a limit, then the longest, so that no processor waits for the last |

`cargo test --release -p nihilo --test changed NAME -- --ignored --nocapture` measures a price for `grip`, `arm_driver` and `joint24`; these take hours.

Asleep, `examples/door-sign` (`hour`) still does no more than 42 times the clock, and not because of its display: half goes into two models that look at their pins every 200 us,
`bq25185` and `pouch`, and half into the copy of the whole circuit that each look at the heat makes, a hundred a second.

Measured and left: of the 90 s that `lever/tip` takes from nothing the test of finished boards has 60, with 1.7 of 4 processors busy. One faulty board alone takes 29 s in the
first round and some 8 s in each of two others, begun late while three processors wait. `each_kept` does not ask `kept/order.rs` yet, for its jobs have numbers and no names.

The longest of our own tests, `a_thermal_fuse` (faults) and `machines_of_another_reader` (mad), nine and seven minutes of a full run: the first waits behind each fault until
the heat rests, up to 600 simulated seconds, which is what it promises; the second plays 74 devices. Nothing in them is done twice, as far as that was looked at.

The board of `joint24` in the tests (`pairs joint`): 66 minutes before, 26 since places that lack a connection are not cooled any more, on a circuit that has been changed since. The
examples laid out with `--effort 4` gain nothing measurable from it and change in nothing: `cargo test -p nihilo --lib the_boards_of_examples_1 -- --ignored --nocapture`, up to `_8`, has a line
for each, and takes up to 75 minutes a piece.

The three longest parts of a full run, by the clock of run 53251223709 on 79c921c8c (2 January, 62 minutes, all green). A test shares its machine with the others of its program, so its time is not its work:

| Part | Minutes | Where they go |
|---|---|---|
| `program 1` | 45: 6 to build, 36 of tests | `project` 17.5: `every_example_passes_its_check` begins after 7 minutes and checks the examples one after the other for 10.5, the last half with little beside it. `view` 10: three looks at the page of 7 to 8 each, side by side. `changed` 3.3, all of it `a_price_asks_no_simulation_again`, which judges `lever/tip` from nothing twice |
| `program 3` | 44: 6 to build, 35 of tests | `dev` 14.5: `what_it_shows_is_on_the_page` begins after 9 minutes and takes 5.4. `quick` 9.7: `an_arm_that_is_too_weak_fails_by_its_full_joint` takes all of it, the last 5 minutes alone. `joint` 3.8, `replay` 3.5 |
| `simulator 2` | 40: 25 of tests | **10.8 are no test: `apt-get` fetched the 110 MB of `gcc-arm-none-eabi` at 180 kB/s** and stood still twice for five minutes; `simulator 1` had it within 44 s in the same run. `small` 7: `spoilt_joints_are_refused` 4.5 |

Done since: that compiler is kept for a month by the parts that need it, and fetched anew when what is kept is broken. The examples are checked two at a time: 264 s instead of 448 on four cores with
nothing beside them. What is left of it is one of them, `arm6`, which takes 245 s when nothing is known: 165 s for what may fail while `estop` is
pressed, 72 s for its solids and what they bear, 8 s for the ends of its joints. Not done: begin the longest test of a program first.

Still open: one attack in `grip` (`drive.reckons`) takes 28 minutes on one processor while three wait the first time; and a resistor of another value voids all that was asked of a board.
