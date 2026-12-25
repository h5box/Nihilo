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
| tenth | closed at 09:30, pushed at 10:47, again about 11:20 with two repairs | repairs of what strangers found (`reviews/blind`, `exam.md`, `stop`, the acceptances), blocks that hold; its last commit splits docs/STATUS.md into STATUS, LIMITS and ESTIMATES (script of `router`) |
| eleventh | 11:15 (the group of joints and the whole arm 11:35), pushed when the tests of the tenth are through, about 12:10 | our own repairs of what the guests found, each with a test of our own; from its commit on we accept. From 11:45 on `docs/`, README.md and AGENTS.md belong to one editor: lines for them go to the coordinator by letter |
| twelfth | 12:50, pushed about 13:15 | code only: small repairs that are verified, the red team that plays other pieces in every scenario, `fab` that judges a converter pulse by pulse |
| thirteenth | 13:50, pushed about 14:15 | documents, nothing else; it also takes `plan/` away, except what the guests still need |

**Nothing of the guests gets on a train** (`guests/answers.md`, first paragraph): no commit of a branch `guest/*`, no file out of `plan/guests/repro` on them, no changed copy of either. Before a branch is handed over its owner looks for that; the
coordinator compares all branches with theirs, file by file and line by line.

## Who tests a train

GitHub, and nobody else: since 25 December, 05:45 UTC, no session runs a part of a train any more. The allowance of the sessions is short, the machines of GitHub are not. `campaigns` builds the merged
tree, runs clippy and the tests of what it had to settle by hand, and pushes. What is red goes to its owner with the name of the test and the first ten lines of the panic; an
owner that rests is not woken for it: whoever needs it repairs it, or the piece waits for the next train.
