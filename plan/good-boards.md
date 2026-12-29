# Good boards that do not all start

**Only behind `NIHILO_FEW_BOARDS=1` since the evening of 28 December.** Two tests refuse it as the usual way: with the limits of the few nobody notices
that a thermometer is 5 degrees off (`parts_on_both_sides`), and a good board with all resistors to one side is refused, because none of the
few comes to the threshold where the firmware says something else (`all_tolerances_to_one_side`). What has to be there first: the effect
of the room, which rules such a reading, apart from the rest, and the direction in which a board gets to its extremes.

## Where the time goes

Production test of the board of the duck, on four cores, one board at a time each:

| what | how many | each | in all |
|---|---|---|---|
| good boards, all steps up to the first act of a person | 513 | about 130 s, nearly all after the firmware | not run to the end; 4 to 5 h by this count |
| boards with a mistake, the same steps | 787 circuits | 18 s to 210 s, 13 tried | 28 h of a processor, 7 h |
| pairs of nets that climb for seconds | 10 seen, there may be more | 512 boards, 1 s each | about 2 min for a pair |

What a second after the firmware costs is the circuit around 3.3 V (73 % to 78 % of the work); whatever makes that faster helps all rows but
the last.

Done: a board that a meter has found before the firmware does not start (f134ce696, 7398aa7f2). Of the sentinel 63 of 135 start all the same.

## New limits

Until the last chip is written nothing changes: all boards of the Hadamard matrix, every single effect, their sum.

From then on there are only the boards that `one_of_few` picks (all low, one for each bit of the number of a factor, all high), and with each of
them its opposite, every factor at the other edge: 16 of 64 boards of the sentinel, 22 of 512 of the duck. The range of a number is
its middle between the lowest and the highest reading, and to each side twice (`UNSEEN`) as far as they reach. So it is today
for all that comes after the first act of a person, without the opposites. New is that voltages and the supply current get the factor, too; today they
would get none. On top come the error of the meter and a quarter of the spread, as before. Lights and pictures: what the boards showed, half and three
times, as before.

## How often a good board would be refused

If effects add up, the present limits hold for every board within its tolerances. The new ones do not promise that. Tried with
random effects and boards whose values lie anywhere within their tolerances (uniform), good boards refused for each number:

| effects | the few | the few and their opposites |
|---|---|---|
| 63 alike | 3 to 6 in 10 000 | 1 in 120 000 |
| 511 alike | none in 12 000 to 3 in 24 000 | none in 12 000 |
| 63 of sizes over two decades | 1 to 3 in 10 000 | 3 in 120 000 |
| two that rule, 61 of a twentieth | up to 2 in 10 000 | none in 120 000 |
| five that rule | 1 to 8 in 10 000 | 4 in 120 000 |

One or two effects that rule are always at both edges, so twice their reach is enough. The gap is where several of
middle size never meet on the few boards. Two values that act on each other are in none of these figures.

A net below: the finished plan goes through at least four boards with all tolerances to one side (`extremes`), from power to the last step. That stays,
and a step that one of them fails goes, as today.

## What still has to start on every board

Nothing for a limit. But a part that complains only on some good boards (`Q013`) is looked for on all boards today; on 22 a complaint that needs
several unlucky values at once may be missed. The full count keeps it.

## Tried

With the layout of the tests, not that of `fab`; before and after.

The sentinel, 16 of 64 boards:

| number | before | now | why |
|---|---|---|---|
| `T=`, any room | 9.54 to 40.5 | -5.76 to 55.8 | the room itself (15 to 35 °C) is an effect that rules, and twice that is asked for |
| `H=`, any room | -14.2 to 120 | -80.6 to 186 | the same; it said nothing before either |
| `T=` against the measured room | 22.5 to 27.5 | 22.2 to 27.8 | this is what finds a bad sensor |
| `H=` against the measured room | 34.1 to 55.9 | 31.4 to 58.6 | the same |
| `V=` | 4.46 to 5.43 | 4.06 to 5.84 | supply of the jig, reference and divider rule, and twice that is asked for |
| current of D2, lowest | 4.05 uA | 4.09 uA | narrower: fewer boards show less |
| current of BZ1 | 5.24 mA to 71.8 mA | 4.06 mA to 71.7 mA | one of the opposites is quieter than all before |

The thermometer at the busbar: two lights, by 2 % (5.72 uA to 5.81 uA, 2.83 mA to 2.9 mA).
Its hints where a contact more would pay off (`Q014`) count one mistake less for each net, and the net that comes to two is not named any more:
voltages of a device at work have wider limits. No step of the plan is concerned.

On both the steps, the seconds of the operator (83.1 and 61.0) and the mistakes that nobody finds (48 and 137) are the same. With
`NIHILO_EVERY_BOARD=1` no board of the sentinel is outside of the limits of the few. The light bar and the board of the gripper have no
firmware: nothing changes there. The time is won where a device at work is slow to simulate; on the sentinel there is hardly any to win.

## The switch

`NIHILO_EVERY_BOARD=1` in the environment of `fab`: all boards start, and the limits are those of before. Whatever one of them reads has to
be within the limits of the few, else the plan ends with `Q016`. Readings are compared and not the ranges of before: those are the sum of
all effects, which no board of the matrix reaches, and with many small effects of the same size the few lie at a tenth of that.

Not compared yet: the duck.
