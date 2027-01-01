# What a maker ran into

Devices designed with `nihilo` by somebody who does not read `crates/`. The five that hurt most first, then each device in the order of its work.

## Worst five

1. **A module that is switched off is fed through its serial lines, and nobody says so.** ESP32 behind a regulator that is off: its supply stayed at
   2.7 V for ever, through TX of the controller, which rests high. Neither `check` nor `sim` has a word about it. Seen only because a scenario
   happened to ask for the voltage. Every battery device with a switched module has this. Letter to parts-base.
2. **Half a year cannot be proved by a day.** Sleep runs 790 times real time, but 42 times as soon as a display is there: 34 minutes for a day. The time
   goes into the talk between simulator and program, two exchanges for each look of 10 ms, while nothing changes. Letter to simulation.
3. **A text on a display can be expected only in the 8 x 8 font.** Whoever draws better letters can count pixels (`lit`) and look at pictures by
   eye. A picture to compare with (`expect paper.glass "test/busy.png"`) would do for every display.
4. **`sim` prints a display of 400 x 300 as 45 KB of braille dots**, also without `--frames`. An agent that reads that has no memory left
   for its work after a few runs. Letter to simulation.
5. **A case can only have the same gap all around, and a part with an edge cannot stand in a notch of the outline.** A glass larger than its board, an
   antenna beside it, a plug for the cell inside: each took a package or another board of my own.

## Door sign (examples/door-sign)

How long, by the clock, for an agent: `init` at 13:34, glass, server and plug as packages by 13:49, the first picture on the simulated glass at the
same time, letters, pages, settings and eleven scenarios by 14:02, the first routed board at 14:06.

What was right the first time and saved a real board:
- The leads of the cell and 1 uF at the charger ring to 6.8 V when it is plugged in; the charger bears 5.5 V. `sim` said so, with the time. 22 uF cure it.
- The glass drains its pump capacitor through the coil into a regulator that sleeps: the 3.3 V went to 4.16 V.
- Right after power-on the divider of the cell is not charged yet, and the firmware took the cell for empty.
- `C035`, `C034`, `C032`, `M001` name the part and the millimetres. `explain` was there for every question but those below.

What misled or did not help:
- There is no `string.h`. Every firmware that talks writes its own `strlen`, `strcmp` and number to text. S010 says so well, but `init` and `explain hal`
  do not, so a file of firmware is rewritten afterwards. A small `text.h` beside `hal.h` would end that.
- `hal.h` cannot let go of a UART; I use `BOARD_NET.tx.pin`, which is written nowhere.
- `mcu.spi(x)` takes a pin for MISO though only SCK, MOSI and CS are wired, and then C002 warns about that net.
- `WlanServer` speaks only when the scenario tells it to. A device that sleeps and asks when it likes needs one that answers (my `door/server`). `nh_model.h`
  names `nh_net.h`, and `nihilo explain nh_net.h` does not know it.
- `before` may not begin with another `before` (E020, clear message).
- `stands on bottom` adds its foot to the size: `limits size` cannot hold the thin case any more.
- "the last that `pc` received" and "battery: a full one lasts 332 days" stand under a scenario of 16 s with a cable in: read them twice.
- C022 speaks of 1.4 W in a sense resistor that is on for a microsecond at a time; no word of `amps` or a duty silences it.
- `pair` wants its nets declared before; the language reference does not say so.

Guessed: what a shop asks for the glass (its page, not a distributor), the time that an access point takes, the self-discharge of the cell.
