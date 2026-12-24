# A hardware project

The device in this directory exists as text. `hw/main.nhl` holds the circuit, the
board, the enclosure, the limits and the scenarios; `fw/` holds the firmware in C.
`nihilo` compiles both into a native program that behaves like the device, and
into the files a factory needs to build it. There is nothing to draw.

## From a wish to a device

1. **Write the wish down so that it can fail.** Budgets go into `limits`: cost,
   size, supply current, ambient temperature, quantity. Everything the device must
   do becomes a `scenario`. Do this first and show it to whoever asked: it is the
   contract.
2. **Choose parts.** `nihilo explain` lists the packages, `nihilo explain
   sensor/sht40` shows one: pins, limits, price, driver. `nihilo add sensor/sht40
   --name env` brings it in and wires supply, ground and bus.
3. **Write circuit and firmware.** `nihilo explain language` is the reference.
   Firmware includes `board.h`, which is generated: a function wired as
   `mcu.pwm(tone)` is `BOARD_TONE` there. Never write a pin name into firmware.
   `nihilo explain board.h` prints it. `nihilo explain hal` has the functions firmware
   may call; `nihilo explain button.h` shows the header a part brings, and
   `nihilo explain button_held` where a name comes from.
4. **`nihilo check`** after every edit. It takes milliseconds. `nihilo explain
   C013` tells what a code means and what to do about it.
5. **`nihilo sim`** runs the real firmware on the whole circuit, for every
   scenario. `nihilo sim boot --wave V3V3 --frames` shows what happened.
6. **`nihilo evolve`** tries the variants the `evolve` block allows and lists those
   that no other beats.
7. **`nihilo redteam`** attacks the device: reversed and noisy supply, sparks, heat,
   cold, cut power, garbage on the buses. Fix what breaks and run it again.
   Most attacks are judged by one scenario: the one that promises most, and of equals the
   shortest. Hundreds of attacks each last as long as it does, so put into it what the device
   does within seconds, and what takes a night into a scenario of its own. Only parts of
   `class connector` are struck and miswired; R009 names what was spared.
8. **`nihilo fab`** lays out the board, builds the enclosure and the test jig, and
   writes everything to `build/fab/`. It refuses while anything above fails.
   `nihilo fab --draft` only lays out the board and shows it, with its size and cost,
   which is quick. `nihilo explain fab` tells what the factory makes and what it costs.
9. **`nihilo deploy`** prepares the order. Ordering costs money: a person decides.

`nihilo view` writes one page that shows the result to people. Every command takes
`--json`. The same commands exist as MCP tools (`nihilo mcp`).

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
  the file `packages/sensor/my-light/package.nhl`, and `hw/main.nhl` says
  `use sensor/my-light` as for any other. "Packages" in the language reference tells what
  goes into it, `nihilo explain model` has the interface of its behaviour,
  `nihilo explain circuit` the equations of its electrical model. Take every number from
  the datasheet, link it, and say in a comment what you had to assume.
- Report what was not verified. `nihilo explain status` lists what the simulation
  does not cover.
- Commit `nihilo.lock`; do not commit `build/`.
