# What changes before the first preview, and what stays from then on

Decided on 1 January 2027, 13:40 UTC, from what each of the five sessions said of its own ground. In `main` by **3 January, 18:00**; what is not ready then waits, and its old form stays whole.

A line belongs here if changing it later would break what somebody has written (a source, a package, a lock, a program in C, a brain in Python), or void what was judged. Everything that can be added later without that is not here.

## What changes

| | what | how it looks | who |
|---|---|---|---|
| 1 | **One number for what one writes against**: the language, `hal.h` and `nh_model.h` together. An older one is understood or told how to move on; a newer one says: renew the program | `nihilo = 1` in `nihilo.toml`, `needs nihilo 1` in a package; both may be missing and mean 1. `NIHILO_API` in the headers | chips |
| 2 | **The board that was laid out belongs to the project.** Today it lies in a cache under the version of the router: whoever clears that or renews the program has another board, and nobody's verdict holds | a file `nihilo.board` beside `nihilo.lock`, text that `git diff` can show, parts by path and nets by name, `format = 1`. The next run takes it, all rules judge it as ever, and only what no longer fits is laid out anew, which is said | boards |
| 3 | **A lock that locks.** Today a changed package is taken with a note | `format = 1`; for each package version, hash, and where it is from; another hash is an error that says what to do, and only `nihilo update` takes the new one and tells what changed | parts |
| 4 | **Prices out of the packages.** A price of tomorrow would change every lock | a table by order number, with date and steps; `price` in a package of one's own still counts | parts |
| 5 | **Chains of links that close**, and a belt over a joint | `rod push from shin at (..) to foot at (..) { .. }`, a ball at either end; `drive .. ratio 5 over shoulder` | robots |
| 6 | **Things that can be moved in a scene** | `loose` and a mass in a `scene`, friction for pairs of materials. The words first; what the solver does not do yet is refused by name | world, with simulation |
| 7 | **Several grounds.** The words, which ground a net belongs to, a `check` that nothing joins the two sides but parts made for it. Pouring copper, creepage and the production test refuse such a board by name until they know it | `net FGND ground` a second time, `net F24 24V over FGND` | simulation, `check` by parts |
| 8 | **A loader that can be renewed**: its frames say which protocol they speak, before the first one is burnt into a board | `STATUS`, `HELLO` | chips |
| 9 | **A real device gives and takes numbers by name**, several of them | `live_takes("speed", ..)`, a struct instead of nine arguments | chips, with page |
| 10 | **Where a device keeps its settings in flash** is a promise, and the linker keeps the program out of there | `hal_store`, in docs | chips |
| 11 | **The verdict of a board counts in the machine** that it sits in; names of boards in faults, attacks and pages with it | [tasks/judge.md](tasks/judge.md), 2 | judge |
| 12 | **Ten commands for everybody**, the others under "more", where they may still change | `init add update dev check sim view fab deploy explain` | coordinator |

On 1 January, 16:50 UTC, nine of them are on the branch of the coordinator and being tested: 1, 3, 4, 5, 6, 8, 9, 10 and 12. Missing are 2, 7 and 11.

## What stays from then on

[docs/PROMISES.md](../docs/PROMISES.md) says it to people. In short: a source, a package, a lock, a `nihilo.board`, `hal.h`, `nh_model.h` and a brain's calls in Python that work with the preview work with what follows, or are told in plain words how to move on. The name of a part's type and
of its pins is what people write: new ones may come, none is renamed.

**Not promised**, and said so: the last digits of a simulation, the length of its steps, snapshots, kept answers, the text of messages, the files below `build/`, and the inside of the crates. Boards of one machine exchange at agreed moments only, so that they may one day run side by side.

## Not now, for it hurts nobody later

An index of packages that is fetched, with the library apart from the program (the lock has its place for it); panels of several boards; flexible boards; two cores in one chip; erasing an external flash; the ratio of a reducer taken from its package; scenarios of an inner machine played in the outer one;
graphics cards.
