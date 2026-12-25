# Closing

This directory goes away on 25 December at 13:30 UTC. Until then everything in it that stays true moves to where somebody
finds it who has never heard of a plan. Who is named below moves it with the last work of the own branch, by 11:30, in one
commit that also deletes it here; what nobody has moved is lost. A sentence that is not true any more is not moved.

| UTC, 25 December | |
|---|---|
| 08:00 | the last large pieces are pushed; both exams and the blind trials run with that program |
| 11:00 | no new feature; repairs, documents, tests |
| 11:30 | the table below is empty |
| 13:30 | last train; whoever makes it red then is left out of it |
| 13:30 | with it `plan/` and what only served it is deleted, except `guests/`; the acceptance (`acceptance.md`) has begun at 11:45 with the eleventh train |
| 14:00 | the real ESP32-C3 is not there any more |
| 16:00 | report to the user |

| here | goes to | who |
|---|---|---|
| `truth/README.md` | docs/TRUTH.md: what was asked of the chip, what it said, what is still different | esp32 |
| `truth/`: programs, steps, records, `board.py`, `lines.py`, `show.py`, `compare.py` | `examples/truth/`, beside what `nihilo compare` needs; comments in `crates/nihilo-native/tests/{cpu/mod,esp32c3}.rs`, `registry/mcu/esp32c3/{fw/startup.c,soc/flash.c}` and docs/STATUS.md point there | cpu, esp32 |
| `facts/measured.md`, `reviews/measured.md` | docs/TRUTH.md, second half: what others have measured, what we say to it, what was repaired since | power-physics |
| `facts/bench.md` | `examples/truth/README.md`: which board to buy and what to measure on it | cpu |
| `facts/boards.md` | docs/FAB.md, where it does not stand there yet | layers |
| `facts/chips.md` | docs/ARCHITECTURE.md in ten lines: which chips, and what a further one needs | stm32-comms |
| `facts/robots.md` | docs/JOINT.md and the packages whose numbers rest on it | joint, arm |
| `facts/library.md`, `parts.md`, `lists/` | docs/PARTS.md: sources that are open to us, how a part is added and tested, and one table of parts that were left out and why | parts-base |
| `reviews/joint24.md`, `reviews/arm-driver.md` | every finding is repaired, or answered in docs/JOINT.md and `examples/arm-driver/README.md` | joint, arm |
| `reviews/parts.md`, `exam.md`, `reviews/rules.md`, `reviews/speed.md`, `later.md` | docs/STATUS.md: results of audits and exams, and "Next", one page | integrator |
| `accept-a/` | every line of its table is repaired, or answered in `examples/arm-driver/README.md`; what a trial needs of the tools becomes a test there | arm |
| `accept-b/` | the same for docs/JOINT.md and the page of joint24; what the tester found good is no news and goes | joint |
| `accept-c/` | the same for `examples/arm6/README.md` | dynamics |
| `faults.md`, `faults/` | docs/ARCHITECTURE.md; the devices become tests | reader-sim |
| `stop/` | tests of `nihilo-check`; docs/ARCHITECTURE.md says on what the proof rests | machine |
| `reviews/boards.md` | every finding is repaired, or answered where its board is described; the rules for a 24 V rail go to docs/JOINT.md, "first switch-on" to each board's README.md | joint, arm, layers, machine |
| `reviews/blocks/` | the devices in `run/` that show a fault become tests of `registry/block/`; the rest is gone | parts-signal |
| `reviews/blind/` | the devices that a judge found fit go to `examples/blind/`, with the wish, the hand-over and the verdict; what is left of the table goes to docs/STATUS.md, "Next" | integrator |
| `patches/`, `repro/` | used and gone | cpu, runtime, reader-sim, esp32 |
| one page of tasks per session | gone; what was not done stands in docs/STATUS.md | everybody |
| `acceptance.md` | its result in docs/STATUS.md | integrator |
| `guests/` | stays until the guests are through (26 December, 03:30); then what they found and what became of it, ten lines in docs/STATUS.md | integrator |

Also gone then: the paragraph about sessions in CLAUDE.md, and from `tools/` whatever only served the train (campaigns
says which). Release notes: README.md, integrator.
