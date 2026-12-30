# Rules for merging

Who owns what, and when a merge is, stands in [README.md](README.md). GitHub runs some twenty jobs at a time for the whole repository, and one merge needs
fifteen of them. So it tests merges, and every branch is tested where it is written.

## Before you hand over

1. Merge the newest merged state into your branch, whether GitHub is through with it or not. Whoever knows the code solves its conflicts.
2. Run `cargo fmt`, clippy and what `python3 .github/parts.py BRANCH origin/claude/trusting-ride-beymu0` prints.
3. Write a letter of at most ten lines: the commit, the commands that ran on it and what they said, what did not run. What never ran does not get on.
4. The message of the last commit of a push ends with `[skip ci]`. One that begins with `WIP` is not taken, and pushed to a branch that is being tested
   it stops the test.
5. A change to a type that others use says in its commit message how to follow, in two lines.
6. Ask before you change `.github`, and when you need macOS or Windows.

## Who merges

1. Takes the commit that the letter names and runs `loosened.py` and `codes.py` on it ([tools/README.md](tools/README.md)). If two branches took the same
   number for a diagnostic, the later one moves. Reads what else stands out: `unsafe`, `todo`, a path of somebody's machine, a new crate, a file with
   somebody else's licence.
2. Compares every branch with `guest/*`, file by file. Nothing of theirs is merged, no changed copy either.
3. Runs `lost.py`, `reverted.py`, `links.py` and `pins.py` on the merged tree and the lines below, and repairs before the push. A lock file keeps the pins of the
   controller: take its owner's, never write one from nothing.

       cargo fmt --check
       git ls-files '*.c' '*.h' | grep -v font8x8.h | xargs clang-format-18 --dry-run -Werror
       cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings
       cargo +1.89.0 check --workspace --locked --target-dir target/oldest
       git grep -nE '^(<{7}|>{7}) '                                    # prints nothing
       grep -oE '^### [A-Z][0-9]{3}' docs/DIAGNOSTICS.md | sort | uniq -d    # prints nothing

   When a branch has touched how circuits, cables or machines are computed (`rt/circuit*`, `src/circuit/`, `rt/world*`, `nihilo-motion`), play the machines
   below `examples/` once more, with the program that `main` has and with the merged one, each with a `NIHILO_CACHE` of its own, and compare them net by net.
   What has moved needs a reason from its owner. On 26 December every test was green, and a machine of two boxes on one cable had 9 V on its supply of 3.3 V:

       nihilo -C examples/arm6 --json sim > OLD.json     # and NEW.json with the other program
       python3 plan/tools/runs.py OLD.json NEW.json

   The last commit writes what depends on everything: `python3 tools/exact_math.py`, and the lock files of the examples, which nobody else touches, with a
   program built from the merged tree:

       for f in $(git ls-files 'examples/*nihilo.lock'); do NIHILO_REGISTRY=$PWD/registry nihilo -C $(dirname $f) check; done

4. Pushes to the main line `claude/trusting-ride-beymu0`, where GitHub runs everything; nobody else tests a part of it again. A second push stops the first test.
5. Sends what is red to its owner, with the name of the test and the first ten lines of the panic, or takes the piece out again. Only a green state goes on
   to `main`, and there the program is built and tried on all four systems once a day (`platforms.yml`, 21:17 UTC, or started by hand).
