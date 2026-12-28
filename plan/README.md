# Plan for the week from 26 December 2026

Working paper of the sessions that build this together; times are UTC. What Nihilo can do stands in docs/STATUS.md, what it leaves
out in docs/LIMITS.md, what is worth doing next in [NEXT.md](NEXT.md), and the smaller faults by their owner in [findings.md](findings.md).
The datasheets of 625 more parts are read into the forms of [reading](reading/README.md), each by two people who do not know of each other; from what both have read
alike a program of ours writes the packages. When the week is over this directory goes away.

At most five sessions work at a time, and the coordinator. That is a decision of the owner of the project, of 25 December, 11:25.

## What the week is for

Nihilo judges one board well and a machine fairly. After the week somebody can say in a paragraph what arm or leg they want, and an agent
gets it to files that one may order. It is reached when

1. two machines with joints have been designed by agents who had never seen Nihilo, and judged by others, with no false green; and so has the main
   board of a small robot with fourteen servos, which then walks on it in the simulator (wish of the owner, 25 December): done on the 26th, the roof window and the
   toy car in [examples/blind](../examples/blind/README.md), the board of the duck; both machines needed more than one round;
2. `examples/arm-driver`, `examples/joint24` and `examples/brain` bear every attack, and have a package that a person has looked through and a page
   for their first switch-on;
3. an arm that is stopped, or loses its supply, comes down slowly instead of falling: done;
4. Nihilo takes in the skin of a robot from outside, says whether board, battery and servos fit and what meets when it moves, and a good-looking duck of
   fourteen joints walks with such a skin in the simulator: [duck/README.md](duck/README.md) (wish of the owner, 26 December; it takes the place of the STM32G431 on a
   real board, which is put off, no board is bought for now);
5. of the seven boards on which the router fails most, laid out twice each, twelve of the fourteen runs are complete: all fourteen are, on the 26th (six the day before);
6. a second of `examples/arm6` takes a tenth of what it takes today, about 200 seconds of one processor;
7. the first answers of a real Arm chip: an RP2040 on a small board gave them on 26 December, and ours has taken them over ([docs/TRUTH.md](../docs/TRUTH.md)): done;
8. a finished board becomes one part of something larger, and the program makes it so by itself: boards without a motor by 28 December. Whatever has
   a motor is watched with joints of a few numbers, faster than the clock, and judged one joint at a time in full: [small.md](small.md) (wishes of the owner, 26 and 27 December);
9. a cheap Arm chip made for motors, the AT32M412, and the AT32M416 beside it, which has CAN FD: one can design with them by 28 December, and by the 29th the
   motor library of their maker, untouched, turns a motor in the simulator (wish of the owner, 26 December). No such chip is at hand: the maker's own programs are the witness: done on the 27th;
10. one command makes the page on which a device can be tried, as [page](page/README.md) was made by hand for two of them: its form, its button, screen, lamp and sound, in the pace of the
    clock on a phone, with the firmware as it is flashed and the circuit in its small form (item 8). First for devices without a motor.
11. people have one page for everything, device or robot, the picture on the left and what one can do on the right; `nihilo dev` keeps it with the source while an agent writes, as front
    ends are written, `nihilo view` gives it away as one file; whether something is right is said by `sim` alone;
    and the page can be joined to a brain on Linux, to cameras in the scene and to real devices: [view.md](view.md) (wish of the owner, 27 December). It takes in item 10 and the
    page of item 8, and comes before all else at the boards.
12. a sample of a product as it lies in a shop, good to look at: a blower for the hand, with a motor 2306, a round board of 28 mm behind that motor, which turns it without a sensor, and a second one with
    charger, button and lights in the handle, on three cells (wish of the owner, 27 December). Helpers of the coordinator make it in `examples/blower`. In the page one presses its button and its own two
    programs turn the wheel: the simulation makes the small form of a board with a motor for looking at, after the acceptance of the 28th, then the page plays two such boards of one machine.
13. a change costs what it changes, on every machine we use: [fast.md](fast.md) (wish of the owner, 28 December). It comes before everything else in the simulation, at the robots and at the coordinator.

## Who does what

| session | branch | owns | begins with |
|---|---|---|---|
| boards | `claude/nihilo-router` | `fab`, `geom`, `mech`, `solid`, `decompile`, the page of `view`, `explain`, `add` | hard boards; then the skin of the duck: [duck/README.md](duck/README.md); webs between vias, what the test of finished boards finds; then item 10 |
| simulation | `claude/nihilo-power-physics` | `native` without the cores, `physics`, `lab` | speed; then item 8: [small.md](small.md) |
| chips | `claude/nihilo-cortex` | `registry/mcu`, `registry/firmware`, `fw/`, the cores in `native`, `examples/truth`, `examples/brain`, `compare` | the six attacks that damage `examples/brain`; the RP2040 that measures itself; then item 9; then what programs of others do at their start and our chips refuse |
| parts | `claude/nihilo-parts-base` | the rest of `registry`, `ir/part.rs`, `lang/partdef.rs`, `check` without machines, the tests of packages | limits that count from another pin, whether a part is still made, taking over a part from KiCad and SPICE |
| robots | `claude/nihilo-arm` | `ir/machine.rs`, the rest of `lang`, `check/{machine,stop}.rs`, `motion`, `python`, the machines in `examples` | item 3 above; then the duck: [duck/README.md](duck/README.md); the stop of the wrist |
| coordinator | `claude/trusting-ride-beymu0` | merging, `.github`, `tools`, `docs` as a whole, exams, blind trials, the real board | |

## Working together

- **One owner for every piece of code.** In files of others change what does not compile otherwise, and nothing else.
- Commit small, push with `[skip ci]`, test in your own container what you touched. Never rewrite pushed history.
- **Twice a day, at 06:00 and 18:00**, the coordinator merges what has been handed over, GitHub runs every test, and only a green state goes to
  `main`. Hand over by a letter of at most ten lines: commit, what is new, what was tested, what is left.
- **Letters arrive at once** (rule of the owner, 27 December: one had lain for 32 minutes). Every letter to another session goes with `priority` `now`. It cuts no command off: it is read as soon as the one
  that runs has ended, after 1 to 4 s where none did, after three minutes where one took five. So no command in the foreground takes more than two minutes, and builds, whole runs and
  waiting go into the background. Say all in one letter. Whoever gets one changes what has to change and goes on where they were unless it says to stop.
- **Five machines work down a list** (since the evening of 28 December), so that nobody's own machine is busy for an hour with a whole crate. A line in `plan/queue.txt` on your own
  branch, pushed, is all: `N ID test COMMIT -p nihilo-lab`, `N ID part COMMIT program 1`, `N ID judge COMMIT examples/blocks/knob fab`; `plan/tools/worker.py` says the rest. ID is a word that
  nobody has used, best with your name in front; COMMIT has its 40 digits. When it is over the machine writes you one line, and `results/ID.txt` on `claude/nihilo-worker-N` says what
  failed. Machine 1 is the coordinator's, 2 is for simulation and robots, 5 for boards, chips and parts; 3 and 4 judge boards for hours, ask the coordinator. They have no LeRobot, no
  firmware of others but ST's and Artery's; CI has. `plan/queue.txt` is not merged. Do not write to these sessions: they think as little as they can.
- A red test is repaired by the owner of the code, first of all. No test, tolerance or promise is loosened to become green.
- **No part moves on a board that has been judged.** A board of `examples` that stands or is routed differently has lost its verdict: a whole run takes up to a day, and somebody may have its order files
  already. Who changes the placer or the router keeps every one of them to the last digit, or asks the coordinator before it is pushed.
- Codes of diagnostics: the next free number of the letter. New dependencies need a reason in the commit.
- On the web a refusal is an answer. Files of others come in only with a licence that allows it and with its notice.
- Nobody takes the ROM or the firmware of others apart to read how it is written. What it does comes from documents, from sources with a licence, or
  from trying it from outside; the comment names which.
- **Guests**, ten sessions with a model of another maker, tried the program until 26 December: what they found serves as a reference and stands in
  [findings.md](findings.md) in our own words. **Nothing they wrote is merged.**

## The first train of the week

Of the eleven things that waited for it eight were merged on the evening of 25 December. Three of the parts follow on 26 December: [first-train.md](first-train.md) says what
each does, in which order, what is to be run, and what is left of the other eight.
