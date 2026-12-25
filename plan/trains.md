# The last trains, from 25 December 03:30 UTC on

GitHub runs some twenty jobs at a time for all of us, and one train is twelve of them. While fifteen branches test themselves there, a train waits an
hour before it starts. So from now on GitHub belongs to the trains, and the four cores in every container do the rest.

1. **Every push of a branch carries `[skip ci]` in the message of its last commit.** Never `WIP`: that cancels a run that is going. Runs that are already
   going may finish. Whoever changes `.github` or needs macOS or Windows asks first.
2. **You run your tests yourself**: what `python3 .github/parts.py claude/nihilo-NAME origin/claude/trusting-ride-beymu0` prints for your branch, before you hand over.
3. **A hand-over is a letter of ten lines to `campaigns`**, a copy to the coordinator only if somebody else must do something: the commit, which commands ran on
   it and what they said, what did not run. What has not run at all does not get on.
4. **From the ninth on, a branch has merged the last tree of `campaigns` before it is handed over**, so that its owner solves the conflicts and not `campaigns`: the newest
   commit of `claude/nihilo-campaigns` counts, also while GitHub has not tested it yet.

| train | hand-overs until | what |
|---|---|---|
| eighth | closed at 03:30 | |
| ninth | 05:45 | all that is ready; the whole arm first |
| tenth | 08:15 | repairs of what strangers found (`reviews/blind`, `exam.md`, `stop`, the acceptances), blocks that hold; its last commit splits docs/STATUS.md into STATUS, LIMITS and ESTIMATES (script of `router`) |
| eleventh | 10:30 | the last new behaviour; from its commit on we accept. From 10:00 on `docs/`, README.md and AGENTS.md belong to one editor: lines for them go to the coordinator by letter |
| twelfth | 12:15 | repairs and documents, nothing else |

## Before a train goes to GitHub

`campaigns` pushes the merged tree with `[skip ci]` and writes its commit to the ten sessions below. Each runs its part in a tree of its own and writes to `campaigns`
within an hour, in five lines: green, or the names of the tests and the first ten lines of each panic. Nobody repairs anything unasked; the owner does. Whoever is in the middle of
something long says so at once, then `campaigns` asks another.

| part | who |
|---|---|
| language, board and decompiler | `placer` |
| heat, attacks and production test | `layers` |
| case and bodies | `solids` |
| simulator | `cortex` |
| simulator, chips | `esp32` |
| whole chain | `router` |
| program | `stm32-motor` |
| packages 1 | `arm` |
| packages 2 | `stm32-comms` |
| packages 3 | `parts-io` |

How, with the names of the table (`tools/setup.sh` must have run once, or half of the tests pass without their referee):

    git fetch -q origin claude/nihilo-campaigns && git worktree add --detach ../train COMMIT && cd ../train
    python3 .github/parts.py main x | python3 -c "import json,sys; print(next(p['run'] for p in json.load(sys.stdin)['include'] if p['part'] == sys.argv[1]))" 'packages 1' > ../part.sh
    NIHILO_PYTHON=/opt/nihilo-python/bin/python CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=../train-target bash ../part.sh > ../part.txt 2>&1; echo $?; grep -a 'FAILED\|panicked at' ../part.txt

For the next train the same tree goes on: `git fetch`, `git checkout --detach COMMIT`; the target directory stays, so only what changed is built again.
