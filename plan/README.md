# Plan for the week from 1 January 2027

Working paper of the sessions that build this together; times are UTC. What Nihilo can do stands in docs/STATUS.md, what it leaves
out in docs/LIMITS.md, what is worth doing next in [NEXT.md](NEXT.md), and the smaller faults by their owner in [findings.md](findings.md).
The datasheets of 1128 parts are read into the forms of [reading](reading/README.md), each by two people who do not know of each other; from what both have read
alike a program of ours writes the packages. When all this is over this directory goes away. The goals of the week before: `git show 01cd6d930:plan/README.md`.

At most five sessions work at a time, and the coordinator. That is a decision of the owner of the project, of 25 December, 11:25.

## What the week is for

The week before made the breadth: boards, arms, a duck, a page for people, a thousand parts. This one makes it fast, true and repeatable. It is reached when

1. **a change costs what it changes** ([fast.md](fast.md)): a run of GitHub takes half an hour when the answers are there, and no more than 45 minutes after a change in the core of the simulator; no fault of a board
   takes a hundred times as long as its neighbour; adding a via asks only the rules that it can touch; and a machine takes over what was judged of the boards in it, so that sixty equal boards are one;
2. **no board in README.md is without a verdict**: both of the blower, the roof window's at the window, `brain`, `joint24` and `arm-driver` pass whole, or stand there as not to be ordered, with the reason;
3. **something real moves**: a ring of lamps and then a servo at the RP2040, by firmware that came out of the simulator unchanged, and an STM32F103 that is loaded by its serial port. Nothing is connected before the person has agreed;
4. **a joint knows where it stands** when its supply comes, in any pose, without somebody who lifts the arm; and it is known why the duck leans 16 degrees on our floor and 11 on that of MuJoCo;
5. **parts come by themselves**: a writer for every family of which there are nine sheets or more, and a package for every sheet on which two readers agree;
6. **the page can be made one's own**: scene and panel in `view.toml`, a camera in the scene, and a brain on Linux at the other end of a socket ([view.md](view.md));
7. **somebody who has never seen Nihilo makes a product with it**, by the `AGENTS.md` alone that `nihilo init` lays beside a project: a sign of electronic paper that lives half a year on its battery, then a soldering iron at a USB-C charger. Where they stumble is what we repair.

## Who does what

| session | branch | owns | begins with |
|---|---|---|---|
| boards | `claude/nihilo-router` | `fab`, `geom`, `mech`, `solid`, `decompile`, the page of `view`, `explain`, `add` | the via that asks everything again, the first page of a board without tracks; then `view.toml` and the camera |
| simulation | `claude/nihilo-power-physics` | `native` without the cores, `physics`, `lab` | the slow faults, in one batch; then machines that take over the verdicts of their boards |
| chips | `claude/nihilo-cortex` | `registry/mcu`, `registry/firmware`, `fw/`, the cores in `native`, `examples/truth`, `examples/brain`, `compare` | the stop of `brain`; programs for the real STM32F103, and for the G431 in the simulator |
| parts | `claude/nihilo-parts-base` | the rest of `registry`, `ir/part.rs`, `lang/partdef.rs`, `check` without machines, the tests of packages | writers: step-up, charger, load switch, H-bridge, gate driver, step-down |
| robots | `claude/nihilo-arm` | `ir/machine.rs`, the rest of `lang`, `check/{machine,stop}.rs`, `motion`, `python`, the machines in `examples` | the place of a joint after power-up; then the floor of the duck |
| coordinator | `claude/trusting-ride-beymu0` | merging, `.github`, `tools`, `docs` as a whole, `plan/reading`, `examples/blower`, exams, blind trials, the real board | |

## Working together

- **One owner for every piece of code.** In files of others change what does not compile otherwise, and nothing else.
- Commit small, push with `[skip ci]`, test in your own container what you touched. Never rewrite pushed history.
- **Twice a day**, the coordinator merges what has been handed over, GitHub runs every test, and only a green state goes to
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
