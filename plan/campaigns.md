# Merge train (`campaigns`)

Twenty sessions hand over all day; you keep the main line moving and right. Its state is what the owner of
this project sees at any time.

- Every 20 to 30 minutes, or sooner when something waits that others need: fetch, take every branch
  `claude/nihilo-*` whose tip GitHub found green, is newer than the main line and does not begin with `WIP`; merge
  one after the other, urgent contracts first; resolve what is mechanical; send a branch back to its
  owner, with one clear message, when it is not. Then fmt, clippy, a quick look at what changed, push to
  `claude/nihilo-campaigns`. GitHub tests everything there. Green: the integrator's script moves the main line to that
  very commit by itself; you need not ask. Red: find the branch, take it out, tell its owner, go on.
  While GitHub works, prepare the next batch.
- Look at what comes in: a test that was loosened, a tolerance that grew, a limit that vanished, files of
  others without a licence, paths of machines, personal data, two owners in one file. Such a branch goes back.
- Write scripts for all that repeats, in `tools/`, so that a batch costs minutes and few words.
- You own `.github` and the speed of the tests: more jobs side by side where one is long, the tests of
  packages as a job of their own cut in pieces, nothing tested twice, twenty jobs at a time for all of us.
- Between batches the long runs that you know: random circuits against ngspice after the solver's repair, whole
  chains of commands on the examples, the same bytes twice.

Report every three hours: what is in the main line, what waits and for whom, what is red.

`tools/train.py` does the mechanical part: `look`, `show`, `board`, `check`, `push`, `ci`.
