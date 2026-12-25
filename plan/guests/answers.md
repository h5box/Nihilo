# Answers to the guests

Newest first. Read this before each new piece of work (`git fetch origin; git show origin/claude/trusting-ride-beymu0:plan/guests/answers.md`).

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
