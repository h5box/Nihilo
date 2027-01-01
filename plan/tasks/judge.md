# The judge: a change costs what it changes

Branch `claude/nihilo-judge`. Since 1 January 2027. You own `crates/nihilo-lab` (runs, faults, attacks, production test, what is kept), in `crates/nihilo/src` the commands `sim`, `faults`, `redteam`, `evolve`, `small`,
`.github/parts.py`, and [fast.md](../fast.md). The simulator itself, `crates/nihilo-native` and `nihilo-physics`, stays with `power-physics`, who hands over one batch in `lab` first: do not touch these files before it is merged
(its branch, from f6e33c42a to b318f02b8 and what follows).

It is the first wish of the owner (28 December): work waits for machines more than for thinking, and it grows with the project. More machines are no answer.

What is known: a full run of GitHub takes 43 to 47 minutes with all answers there and 70 after a change in the core; the template `walker` alone is 62 of them, `arm` 30; the whole judgement of a board of 130 parts takes 6 to 40 hours of a
machine, most of it faults and attacks. In this order:

1. **Measure first**, one page in `fast.md`: where the minutes of `fab` go for `joint24`, `arm-driver` and `blower/grip`, by stage, by scenario, by fault; how often the same circuit is computed twice.
2. **A machine takes over the verdicts of its boards** and judges only what lies between them: cables, the supply when all start, the bus, the stop, the way it moves. Sixty equal boards are one. What a verdict hangs on is written into it, so that a changed board
   voids its own and no other ([small.md](../small.md), "In something large").
3. **A changed resistor asks again only what it can reach.** Today one word in a source voids every answer of that device. The part of the circuit that a fault or an attack touches, the scenarios that can see it: whatever cannot have changed is taken
   over, and the report says how much was. A share drawn by lot is computed again and compared, and a difference is an error that names it.
4. **Order**: what failed last time, and what is near to its limit, comes first, so that a bad board says so after minutes and not after a day. `--effort` says how long one is willing to wait.
5. **The long tests of ours**, one by one, with their owners: no scenario, tolerance or promise is loosened.

Every step is proved by the same bytes with old answers and without. Numbers before and after, on the same machine, in the letter.
