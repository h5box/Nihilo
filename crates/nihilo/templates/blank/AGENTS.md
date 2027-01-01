# A hardware project

The device in this directory exists as text. `hw/main.nhl` holds the circuit, the
board, the enclosure, the limits and the scenarios; `fw/` holds the firmware in C.
`nihilo` compiles both into a native program that behaves like the device, and
into the files a factory needs to build it. There is nothing to draw.

## From a wish to a device

1. **Write the wish down so that it can fail.** Budgets go into `limits`: cost,
   size, supply current, ambient temperature, quantity. Everything the device must
   do becomes a `scenario`. Do this first and show it to whoever asked: it is the
   contract. What the person will do with it belongs there, too: whatever your note for
   them says ("press the button, then set the weight on it") is played by a scenario,
   step by step and with the pauses a person makes. A scale once passed everything and
   refused the first weight, because nobody had played its own instructions.
2. **Choose blocks, then parts.** `nihilo explain` lists the packages, and first the
   finished circuits below `block/`: a supply behind a plug, a bus on a cable, a stop. Take
   one wherever it fits. Its brief, `nihilo explain block/input-24v`, says what it bears and
   what has to stand outside of it. `nihilo explain sensor/sht40` shows a part: pins,
   limits, price, driver; `nihilo explain sht40` and the name of a part, such as `bss138`,
   find it too. `nihilo parts "transistor
   volts>=60V amps>=20A"` finds them by what they stand, the cheapest first. `nihilo add
   sensor/sht40 --name env` brings one in and wires supply, ground and bus.
3. **Write circuit and firmware.** `nihilo explain language` is the reference.
   `nihilo explain example` is a whole device to copy from: a button, a light, text on a serial port.
   Firmware includes `board.h`, which is generated: a function wired as
   `mcu.pwm(tone)` is `BOARD_TONE` there. Never write a pin name into firmware.
   `nihilo explain board.h` prints it. `nihilo explain hal` has the functions firmware
   may call. There is no C library, so no `printf`, `strlen` or `malloc`: `hal_text.h` has
   the length of a text, comparing, numbers to text and back, and `memcpy` and its kind;
   `sqrtf` is the only mathematics. `nihilo explain button.h` shows the header a part brings, and
   `nihilo explain button_held` where a name comes from.
4. **Let it run while you write.** Start `nihilo dev` once, in the background, and leave it
   on: whatever is saved is checked, built and running again, at the second where it was.
   After each edit type `nihilo dev` once more in the same directory. That starts nothing. It
   waits until your edit runs and says, in at most forty lines, what is wrong with the source,
   what the device has printed since you last asked, which lamps glow, what turns and what
   gets warm; it ends with 1 if the edit does not run. The address that the first one printed
   is a page with the device on it, to be turned round and pressed: give it to whoever asked for
   the device. What they say there about a part ("this is too high") stands in `build/dev/notes.json`,
   with the file and line that it is about: do it, then take the note out of the file.
   `build/dev/now.png` is a picture of the same page. `nihilo check` looks at the source alone, in
   milliseconds. `nihilo explain C013` tells what a code means and what to do about it.
5. **`nihilo sim`** judges; `nihilo dev` only shows. It runs the real firmware on the whole
   circuit, for every scenario. `nihilo sim boot --wave V3V3 --frames` shows what happened, `--who V3V3` who takes the current.
   `--exact` takes the finer steps that `redteam` and `fab` insist on; run it once before them.
6. **`nihilo evolve`** tries the variants the `evolve` block allows and lists those
   that no other beats.
7. **`nihilo redteam first`** before the first draft of a board: a spark into each contact, slipping
   wires, a supply the wrong way round. What it breaks wants parts at the connectors, and so another layout.
   **`nihilo redteam`** attacks the device: reversed and noisy supply, sparks, heat,
   cold, cut power, garbage on the buses. Fix what breaks and run it again. A finding ends
   with the command that repeats that one attack and writes its voltages to
   `build/redteam/`: start with the first thing that goes beyond its limit there.
   Most attacks are judged by one scenario: the one that promises most, and of equals the
   shortest. Hundreds of attacks each last as long as it does, so put into it what the device
   does within seconds, and what takes a night into a scenario of its own. Only parts of
   `class connector` are struck and miswired; R009 names what was spared.
8. **`nihilo fab`** lays out the board, builds the enclosure and the test jig, and
   writes everything to `build/fab/`. It refuses while anything above fails.
   `nihilo fab --draft` only lays out the board and shows it, with its size, its cost and
   the share of assembly mistakes that the test of finished boards finds: soon enough to
   give that test more to go by. Size, cost and pictures come first, that share can take
   minutes. `nihilo explain fab` tells what the factory makes and what it costs.
9. **`nihilo deploy`** prepares the order. Ordering costs money: a person decides.

`nihilo diff ../before` tells whoever has to approve a change what it means: promises that
became LOOSER, stricter or are GONE, price, size, parts, connections, firmware. `../before` is
the older state in a directory of its own, as `git worktree add ../before main` makes it.
`--measured` also runs both and compares the numbers.

`nihilo view` writes one page that shows the result to people. Every command takes
`--json`. The same commands exist as MCP tools (`nihilo mcp`).

`nihilo sim --live` keeps pace with the clock on the wall and lends the device's serial cable to
other programs. `nihilo firmware` compiles for a board that is there already.

When a real device misbehaves: put `firmware/black-box` into the firmware (its header says how), save what
the device prints, and `nihilo replay FILE` tells when it leaves the simulation and what explains it.

## Before you hand it over

Devices have been designed from one paragraph by agents that had never seen this program, and judged by others.
What passed every check here and was wrong all the same:

- **The ends of your own ranges.** A toy car counted slots that its own package allowed to be 0.4 to 0.6 of the
  pitch, and was only ever played with 0.5. With 0.6 it drove half as far again. Play every promise at both ends
  of each range that you have written down.
- **How short the shortest thing is.** That car looked at its sensors every 8 ms, and what it waited for could be
  over after 3. Work this out before you choose the timer, and play the fastest case.
- **How somebody leaves it.** A gripper whose wrist had been turned by hand while the power was off ran 30 degrees
  by itself at the first tap of a button. Begin a scenario in every state that a hand, a loose plug or a button
  held down can leave.
- **What it says when something is wrong.** A pressed emergency stop was reported as "too much current". Cause each
  fault that the device can name, one by one, and read what it names.
- **What only you have read.** A value read off a curve, the price of one broker, a friction that you guessed:
  nothing here checks them. They belong at the top of your note to whoever asked.

Then hand over what `nihilo explain limits` says was not simulated, and what the test of finished boards does
not find.

## Machines, and what is not a board


- `nihilo solids` makes the brackets, links and housings of the source, as STEP and STL.
- `nihilo motion` tells what each joint of a machine has to hold, and writes its bodies as
  MJCF and URDF for other simulators.
- `nihilo compare record.txt` holds the simulation against what the real device wrote to its
  terminal, value by value; `tolerances.txt` says what may differ.
- `nihilo fit` finds stiffness, friction and delay of a robot's joints in a record of it.

"Machines" in `nihilo explain language` joins several devices, cables and moving links
into one; `check`, `sim`, `view`, `fab` and `deploy` take such a project like any other.

## From an old board

`nihilo decompile FILES --out DIR` turns the files a factory once got (Gerber, drill,
BOM, placement list) into a project. It does not read photos. If a photo or the board
itself is all there is, look at it yourself: read the markings, find the parts with
`nihilo explain`, write circuit and board into a new project, and let `check` and `sim`
tell whether it makes sense. Ask for what a picture cannot show, such as tracks under a
part or the value of a capacitor.

## Rules

- The scenarios are a promise. Do not weaken or delete an expectation to turn a run
  green. If one is wrong, say so and why.
- Fix causes. An added pull-up that silences C013 on a bus that is wired to the
  wrong pin helps nobody.
- If the registry lacks a part, write a package of your own. For a light sensor that is
  the file `packages/my/level/package.nhl`, and `hw/main.nhl` says
  `use my/level` as for any other. If you have a symbol and a footprint of KiCad, `nihilo import` begins it. `nihilo explain packages` tells what
  goes into it, `nihilo explain model` has the interface of its behaviour,
  `nihilo explain circuit` the equations of its electrical model. Take every number from
  the datasheet, link it, and say in a comment what you had to assume.
- Report what was not verified. `nihilo explain limits` lists what the simulation
  does not cover.
- Commit `nihilo.lock`; do not commit `build/`. E012 says that the packages are others than
  those it names, as after a new program: `nihilo update` takes them, and then judge anew.
