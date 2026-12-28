# Working on Nihilo

Nihilo compiles one text source of a device into a program that behaves like the finished
device and into everything a factory needs to build it. README.md says what it does,
docs/STATUS.md and docs/LIMITS.md what it leaves out, docs/ARCHITECTURE.md how it is made and which contracts
hold between the crates, docs/LANGUAGE.md what a source may say, docs/PACKAGES.md what the package of a part may.

In the week from 26 December 2026 five sessions and a coordinator work side by side: plan/README.md says
who owns what and how work is handed over, plan/NEXT.md what is worth doing next.

## The machine

    tools/setup.sh                        # referees: ngspice, QEMU, KiCad, OpenCASCADE; once, minutes
    export NIHILO_PYTHON=/opt/nihilo-python/bin/python CARGO_INCREMENTAL=0
    cargo test -p nihilo-fab --test route # one test program; whole crates take minutes
    cargo build --release --locked -p nihilo

A test whose referee is missing says so and passes: install them before you believe a green run.
`NIHILO_REGISTRY=registry` makes a finished program read the packages from the directory, so a
new package needs no new build. `NIHILO_CACHE` moves the cache of compiled devices. `NIHILO_COMPILED` moves
only what clang has made: one directory for all tests spares most of their minutes, which go into compiling the same
simulator for each, and every test still computes its results itself (`--test firmware_build` has to go without, for it
looks at what is compiled again).

Before a commit: `cargo fmt`, `clang-format -i` for C (not `font8x8.h`), and
`cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings`.

## Rules

- Deterministic: the same input gives the same bytes, with any number of threads.
- Units are SI, `f64`; lengths of geometry are millimetres and say so (`_mm`); temperatures °C.
- What a user can do wrong becomes a `Diag` with a code explained in docs/DIAGNOSTICS.md and a
  hint what to do. Nothing a user writes makes the program panic.
- Nothing is claimed that was not computed. What a stage leaves out stands in docs/STATUS.md or docs/LIMITS.md.
- A number about a part comes from its datasheet; the package names the document. What no
  document says is marked as an estimate where it stands.
- Programs of others are referees in tests, never needed at run time; clang is the only exception.
  Before you take code or data of others, read its licence: this repository is public.
- A test comes before the repair and fails without it. No test, tolerance or promise is loosened
  to become green. New behaviour is compared with something that is not our own work: a published
  number, a formula, another program.
- No stubs, no `todo`, no `unsafe`, no fallback that nobody is told of.
- Code, comments, documents and commit messages are English. A comment gives a reason or a unit,
  not a repetition of the code.
- Everything committed is public and under the Apache License 2.0 (LICENSE): no files of others without
  a licence that allows it, and those are named in NOTICE; no personal data, no paths of your machine.

## Packages

A part is a directory below `registry/`; docs/PACKAGES.md says what it holds. What
belongs in it: pins and pads from the datasheet's own table, footprint from its land pattern,
ratings, a price with its date, a model if it does anything, a driver if firmware talks to it,
and tests beside it.
