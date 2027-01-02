# Side by side: the boards of a machine at the same time

Branch `claude/nihilo-side-by-side`. Since 2 January 2027. You own `crates/nihilo-native/rt/core.c`, `core.h`, `serve.c`, `host_*.c` and `crates/nihilo-native/src/build.rs` and `session.rs`, lent by `power-physics`. `circuit.c` and what belongs to it is the
ground of [the step](steps.md), who changes it in these days: say what you need there in a letter, or agree on a cut.

**Why.** One run uses one processor, however many boards the machine has. `arm6` takes 100 s for a second, the duck goes at a twentieth of the clock, and a body of thirty joints on real boards is out of reach. The owner wants whole humanoids, with the computer that thinks
for them beside. More machines are no answer (28 December); all processors of the one that is there are.

**What is known.**

- A machine is compiled into *one* circuit with one clock, its cables among the parts (docs/ARCHITECTURE.md, where `Stand` is explained). A signal wire there has its resistance only, so a level is on the other board in the same picosecond.
- There is a second kind, `nh_nodes`: equal devices that talk over `nh_chain` go on in turns of less than `NH_LINK_DELAY` (100 us), and come out the same in whatever order they take their turns (`end_of_turn`, `nh_run` in `core.c`). Those could be given to threads as they are, without one byte changing.
- [PROMISES.md](../../docs/PROMISES.md) keeps the way open: a signal from one board to another may arrive up to a few microseconds later or earlier than today.
- Large machines without joints play each board in its small form (S055, [small.md](../small.md)); that stays and multiplies with this.

**In this order.**

1. *Measure what there is to gain*, half a day at most: for `arm6`, `duck`, `fetch`, `busbars/four` and `blower` the share of the work of each board, how often something crosses a cable, and by which wires (supply, ground, CAN, serial, stop). The largest board is the limit: say what four and sixteen processors can bring.
2. *The nodes of `nh_chain` in threads*, as the first step that costs nobody anything: the same bytes with one thread and with many.
3. *A design on two pages*, `plan/side-by-side.md`: where a machine is cut, what each side is told of the other in between, how long a stretch may be, and how wrong it can get. A supply that two boards share and a stop that has to act within microseconds are the hard cases; a stretch that proves too long is taken
   back and played shorter, or the two boards stay one. Send it to the coordinator before you build it.
4. *Build it* for the machines above. What cannot be cut is played as today, and the report says so.

**What holds.** The same bytes with any number of threads, on any system: that is the first rule of this project. Machines that are cut are compared with the same machine uncut, which is our referee here, in every scenario of the five. The stop of an arm stays on time. Threads exist on Linux, Windows and macOS
and not in the page (wasm), which goes on with one. Nothing waits by spinning while `nihilo lab` keeps the other processors busy with other runs: many runs side by side use the machine better than one run in many threads, so threads are for who waits for *one* (`dev`, `sim` of a machine, `--live`). **Aim: `arm6` two and a half times as fast on four processors.**

**When.** The preview goes out on 4 January from what is in `main`. None of this goes into it. It lies on your branch, tested, and is taken right after.
