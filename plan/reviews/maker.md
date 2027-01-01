# What a maker ran into

Devices designed with `nihilo` by somebody who does not read `crates/`. The five that hurt most first, then each device in the order of its work.

## Worst five

1. **What a datasheet forbids stands in a comment of the package, and no check reads it.** I put 22 ohm into the USB wires of a bridge whose maker forbids just that, every spark test
   turned green, and it went to the coordinator as a repair. Only an unrelated error of the layout made me read the package again.
2. **A module that is switched off is fed through its serial lines, and nobody says so.** ESP32 behind a regulator that is off: its supply stayed at
   2.7 V for ever, through TX of the controller, which rests high. Neither `check` nor `sim` has a word about it. Seen only because a scenario
   happened to ask for the voltage. Every battery device with a switched module has this. Letter to parts-base.
3. **Half a year cannot be proved by a day.** Sleep runs 790 times real time, but 42 times as soon as a display is there: 34 minutes for a day. The time
   goes into the talk between simulator and program, two exchanges for each look of 10 ms, while nothing changes. Letter to simulation.
4. **A text on a display can be expected only in the 8 x 8 font.** Whoever draws better letters can count pixels (`lit`) and look at pictures by
   eye. A picture to compare with (`expect paper.glass "test/busy.png"`) would do for every display.
5. **One attack on a whole device costs as much as all its scenarios.** `redteam 'esd ...'` of the door sign plays every scenario first, ten minutes and more, before the spark that I
   asked for. A device of forty lines around the same socket answers in 7 s. Nobody tells a maker to build such a bench, and who waits ten minutes for each try tries less.

The sheet that told the buyer of a cell that nothing is soldered stood first here; it is repaired, see "The package of cell-light".

Until 1 January, 16:30, all this was written without reading `crates/`. From then on I have read the files behind the sheet for the order and the jig, to repair them.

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

Later, from the attacks and from the worker:
- `nihilo redteam "one attack"` plays every scenario with moving supplies first. To see whether 22 ohm cure a spark took more than ten minutes for a device
  that sleeps an hour in one of them. The command that a finding names should play that attack alone.
- What did help: the socket, the clamp and the bridge alone in a device of 40 lines. Five clamps in both directions in 40 seconds, and the one that holds without a resistor was among them.
- A socket for a cell cannot pass: 9 V fit into it. Every device with a cell has to solder it in (`battery/cell-pads`) or to protect itself against three
  cells. `check` could say so in the first minute, when it sees a cell with a plug on a connector.
- **`sim` prints a display of 400 x 300 as 45 KB of braille dots**, also without `--frames`. An agent that reads that has no memory left
  for its work after a few runs. Letter to simulation.
- **A case can only have the same gap all around, and a part with an edge cannot stand in a notch of the outline.** A glass larger than its board, an
  antenna beside it, a plug for the cell inside: each took a package or another board of my own.

`make-sign-5` has passed whole: 314 attacks survived, 2 not judged, 33.29 USD a device at 100. I read its package as its buyer. The list of the leads named only the plus of the
cell, for ground goes to the socket for USB as well and was taken for a plug: my own sentence of the same day, found by reading what came out and by no test. Repaired.

## The package of cell-light, read as its customer

The first five points are repaired: `order.md` has a section for the leads, with the order of cutting, a place for each part without a printed name and the whole
price at its head; `jig.md` names the holes and says what a multimeter alone finds.

- **order.md, "What you buy and connect to the board", ends with "None of it is soldered to the board".** The cell is: its plug has to be cut off and its two leads soldered
  to `+` and `-`. Nowhere does the package say so, nor that both leads in one cut short a cell of lithium. The worst place for a wrong sentence.
- The two holes for the cell have one name: in `jig.md` "P4 touches TP1, PLUS, plus of the supply 4.2 V" and "P8 touches TP1, MINUS, the meter". Step 1 of order.md calls them one test
  point of blank metal on the component side. The word `+` or `-`, which is printed, would tell them apart.
- The bill at the head says 135 USD, the page of the report 35.02 USD a device, and 5 x 35.02 is 175: the cells for 39.75 USD stand in a table at the far end. One
  line at the head, "and 39.75 USD for what you buy elsewhere", closes the gap.
- "no room for the names of R1, R2, C8 and 14 more" stands in the terminal only. Who holds the board with a magnifier, as step 10 asks for, looks in vain for R6 beside R5.
- The jig wants 30 spring contacts and a programmer for 5 lamps. It works without, `--practise` shows that; what a person with five boards and a meter can leave out, nobody
  says.
- Good: "The page comes with OSP, which is wrong here", the list of what to look at first and why, the chip for which no substitute will do, and "What nobody has verified". Seldom does a
  seller say that much against himself.

## Solder pen (examples/solder-pen)

Begun at 14:08, the first controlled tip at 320 C at 14:31, in the simulation. Board and case
were drawn at 15:43: 18 x 100 mm, parts on both sides, every connection made, two errors left.

What was right the first time:
- A model of the tip with two masses, fitted to the four heating times in the maker's manual, and a controller that reckons with both: 2 C too much at the end, at
  the first try. Nobody has to burn a tip for that.
- `faults` and `safety` ask the right question before there is a board. A shorted cut-off transistor was told by nobody with a weak charger, for the firmware asked
  for 20 V first and tried the transistors after that: a mistake that I had made and never would have found.
- Seven scenarios of nine stood when I changed the tip for one of 6.2 ohm. The two that fell showed a real mistake: switched on with a hot tip, the iron took
  its thermocouple for 15 % more ohm and reckoned with the wrong tip.
- The line `warmth` said that the sensor would read 250 C too much: I had soldered the tip to the board, in the source. It belongs beside it, `off-board`.

What misled or did not help:
- `diode/bav199` is bought because it leaks next to nothing, and leaks 44 nA in the simulation: its forward curve alone was fitted. 18 C too much at the
  thermocouple, found in minutes only because every voltage can be looked at.
- E041: a function of the controller may not be called like a net, `mcu.out(heat)` beside `net HEAT`. Four times in one day.
- Parts under a display that stands 1.5 mm high: F001 names one that collides, then the next. I had to move six parts to the other side by hand, one after the other.
  `no room under screen: amp, allow, judge, heat, coil are higher than 1.5 mm` in one message would have saved four rounds of two minutes.
- `place heat bottom` is the solder side and `edge bottom` the lower edge. Both stand in the same block.
- `when` in `safety` knows `set`, `pulse`, `press` and `send`, not `hang`. "When the program stands still, it gets cold" is the first promise of an iron, and can only be asked
  of one scenario.
- I told others that the draft had passed, and it had not: an error stands between eighty lines of progress, and the last lines say sizes and price. The last line of a run
  with errors should say so.
- A safety promise at HELD, a net inside, made a shorted transistor "dangerous" that lets nothing get hot. It stands at the contact of the tip now; that the latch opens by
  itself is asked in `hangs`. `faults` does not say which net a person can touch, and could ask.
- Twice `faults` gave up a pair of faults as `not decided`, 2.4 s of the device for 130 s of a processor, without saying what rings.
- A step-down converter at 20 mA makes a minute of scenario two and a half minutes of waiting. The line `slow` says so, and by whom; that is good.
- No maker says where the contacts of a TS100 tip lie, or what its thermocouple gives. What a designer knows from others' firmware is not a source here, rightly, and
  so two numbers of this iron are estimates until somebody holds a thermometer to it.
- The attack "supply plain with ripple" joins a second charger to the socket in which the first one is: 20 V on 5 V, 71 A, and the iron was to blame. `docs/LANGUAGE.md` says
  that a socket takes one cable, and scenarios keep to it; the attack does not. I took the second charger out, for the first can play a weak one (`speaks 0`).
- A stimulus of my own that means "no tip in the handle", 0 or 1, was mixed into `tolerance` as 0.93 of a missing tip. The cure, to set every such thing in every
  scenario, is in `docs/LANGUAGE.md`, and no message names it; the help "let the device cope with it, or allow for it in the scenario" sent me to the circuit first.
- `redteam` was my first look at the iron as a stranger treats it, and worth the two hours: a bus that is held once leaves the display dead, a spark at the contact of the tip
  reaches the fuse, and a comparator carries 6 mA of its 4 whenever the plug is pulled. None of that had shown in ten scenarios.

## Printer board (examples/printer-board)

Begun at 14:42; at 14:59 four drivers answered, the guard closed and the computer had its greeting, in the simulation.

What was right the first time:
- S047 ("the firmware switches `beat`, but the pin is no output"), S002 (the clamp of the USB socket fed the computer from behind) and the note of the driver about
  "a byte without its stop bit": three mistakes of mine, each found in a minute, and each would have cost a day on a real board.

What misled or did not help:
- The worst: four drivers that chop cannot be simulated in a useful time. Ten millimetres of one carriage take minutes, and a whole judgement plays thousands of such
  stories. A printer, a plotter, a CNC and a slider are the same board.
- There is no stepping motor in the registry, only a winding in the tests of the drivers. I wrote one that turns, lags and loses steps.
- A test of a package of the project (`packages/my/level/test/`, docs/PACKAGES.md) does not find the package that it tests: E010 `there is no package`.
- No sense resistor between 10 milliohms and 0.56 ohm: 110 or 150 milliohms, 1206, is what every board with a TMC2209 has.
- E041 a fifth time: `mcu.adc(hot)` beside `net HOT`.
