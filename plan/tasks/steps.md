# The step: a circuit asks again only what has changed

Branch `claude/nihilo-steps`. Since 2 January 2027. You own `crates/nihilo-native/rt/circuit.c`, `circuit_tables.h`, `nh_circuit.h` and `crates/nihilo-native/src/circuit/`, lent by `power-physics`, who keeps the models,
`small.c` and `nihilo-physics` and whom you ask when a law of a part is in question. `core.c` and `serve.c` belong to [side by side](side-by-side.md).

**Why.** Every verdict is some hundred runs, and each waits for this loop. Whoever has a motor or a converter on the board waits most. One second of `examples/blower/drive` takes about a minute of a processor in `Fast` and some 13 minutes in `Exact` (one scenario of a second, seen in a `fab`; nobody has measured it alone), one of `joint24` 15 s, one of `arm6` 100 s.
It is what stands in the way of bodies with dozens of boards. More machines are no answer (the owner, 28 December).

**What is known.** 121 samples of `blower/drive`, `comes-up`, `Fast`, one processor, on 2 January: 57 % lie below `plan()`, 30 % in the instructions of the chip (`nh_core_run`), and no function alone has more than 13 %. So it is how often it is asked, and how
much is asked each time, and not one slow line. It is one board and one scenario: measure the others first. [speed.md](../reviews/speed.md) says what was tried before you; read it whole, or you do it twice. Of it above all

- a supply that moves is told to the others in stairs, and each stair plans every network at it anew, those at rest too: 44.7 million plans for 375 000 steps in one run ("4. Between two steps of the supplies");
- a step of the supplies costs the work for all of them where only one has moved ("What keeps the supplies of the duck awake", its last lines);
- two ideas that did not pay there: a load as a mean, and a start after a corner without small steps.

**In this order.**

1. *One page of numbers*, in `speed.md`: for `blower/drive`, `joint24`, `duck/board`, `busbars/reader`, `arm-driver` and `brain` the steps, the plans for each step, how many of them gave the same plan as before, and the processor's time by share. `nh_circuit_work` counts without a clock.
2. *What did not change is not planned again*: networks at rest at a supply that moves within their error; of the supplies only those that the change reaches.
3. *A switch that goes the thousandth time the same way.* A bridge and a converter go through the same few forms in each period. What was factored for a form is kept; ask whether the way through a whole period can be.
4. *Faults that take a hundred times as long as their neighbours*: `lbuck open`, `let_in.EN_UVLO to GND` and `buck.EP to buck.SW` of `joint24` take ten minutes to more than an hour each where others take one. Why?

**What holds.** No test, tolerance or fidelity is loosened, and the referees stay (`circuit_half circuit_power circuit_referee circuit_rules circuit_speed`, `small`, `-p nihilo --test converter`, the packages). Last digits may move, for nobody has promised
them ([PROMISES.md](../../docs/PROMISES.md)), a verdict may not. Each step says its number before and after, by counted work and by the processor's time, both programs in turn on an idle machine: a busy one halves the speed. **Aim: a third of the time on `blower/drive` and `joint24`.** If it
cannot be reached, say why, with the numbers; that is a result.

**When.** The preview goes out on 4 January from what is in `main`. None of this goes into it. It lies on your branch, tested, and is taken right after.
