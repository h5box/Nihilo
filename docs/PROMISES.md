# What stays

From the first preview on, 0.1, whoever builds on Nihilo may rely on this page. What it promises changes only with a way over: the new program reads the old form, or says in plain words what to write
instead. What it does not promise may change with every version, and the notes of a version say so only where it matters.

## Promised

| what you write or keep | what stays |
|---|---|
| a source, `*.nhl` | every word and what it means. Words are added |
| `nihilo.toml` | its keys. `nihilo = 1` is the number of all that you write against: the language, `hal.h` and `nh_model.h`. It is raised when one of them breaks, and then the program reads the old one or says what to write instead. An older program reads nothing of a source that is for a later one (E006) |
| `nihilo.lock` | it fixes each package by its content. A newer program that brings another package says so (E012), and takes it only when you tell it to, by `nihilo update` |
| `nihilo.board` | the board as it was laid out. No newer router moves a part or a track of it |
| `view.toml` | its keys, for what stands on the page of a device and where |
| a package of your own | its form, and the functions and structs of `nh_model.h` that its model calls |
| firmware in C | the functions of `hal*.h`. What a driver of a part offers may change, and then the notes of the version name it |
| settings in flash | where each chip keeps the block of `hal_store.h`, and its form, as the table there has it: a new program finds what the old one has stored |
| boards that are loaded through a bus | a newer hub always gets on with an older `firmware/bus-loader`: HELLO, ENTER and STATUS stay as they are |
| the names of parts, types and pins in the library | none is renamed or taken away. A part that nobody makes any more stays, and `check` says so |
| a brain in Python or any other program | the requests and answers of `nihilo step` and `nihilo dev` ([STEP.md](STEP.md), [DEV.md](DEV.md)) and the calls of `nihilo_gym`. Fields are added |
| the commands `init`, `add`, `update`, `dev`, `check`, `sim`, `view`, `fab`, `deploy`, `explain` | their names, their arguments, and that 0 means kept, 1 not kept, 2 not understood |
| the codes of messages, such as `E012` | what a code means. Each is used once and never for something else |

## Not promised

- **The last digits.** A result is the same to the byte with the same program, whatever the system and the number of threads. Another version may take other steps, and then a voltage differs in its last digits and a verdict that hung by a hair turns. Keep the
  margin that `sim` prints.
- **What a board looks like that is laid out for the first time.** Another version finds another one, and another price.
- **Time.** How long a run takes, and what of earlier runs is taken over.
- **The words** of messages and reports, the pages, and every file below `build/`. The files for the factory follow the factory.
- **What runs on the line between `nihilo dev` and a board.** Both sides of `firmware/live` are to be of one version.
- **The commands under "more"** in `nihilo --help`, and the crates: whoever calls them from Rust begins anew with each version.
- **The moments at which the boards of one machine hear of each other.** Today they take their steps one after the other. They will run side by side, and a signal from one to the other then arrives up to a few microseconds later or earlier.

## And nobody promises

that a device does in your hands what it did in the program. How far that goes is the matter of [STATUS.md](STATUS.md) and [LIMITS.md](LIMITS.md).
