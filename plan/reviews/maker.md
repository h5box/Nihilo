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

## The first hour of a newcomer (2 January, the archive of 79c921c8c)

An empty directory, a home of its own, nothing but the archive for Linux, its `README.en.md`, `nihilo help`, `init` and `explain`. The one who tried it has made devices with
Nihilo for two days and knew the words; what a stranger to the language stumbles over at first sight is therefore missing here. Four cores. Times by the clock.

It went through, the whole way: unpacked and `init --from sentinel` at 06:48, `check` in 0.15 s, the first `sim` in 11 s, `dev` with its page in 16 s and an edit running 1.7 s after it was
saved, `fab` in 5 min 38 s, `deploy` at once. Then a device of my own: a tea timer with a knob that turns and is pressed, a display and a buzzer, from `nihilo init tea`
at 06:52 to a `fab` that passes at 07:07, 15 minutes, with two rounds of `fab` of 3 min 42 s and 2 min 39 s. 28 parts, 161 attacks survived, 6.43 USD at 50 pieces. But its case cannot be closed: see the first line.

### To be repaired before the release

- **The case of a knob cannot be closed, and everything is green.** REPAIRED: `opening shaft`, a round hole and no cap, with the tip of the shaft as its height. What was wrong: the shaft of `switch/ec11e` ends 24.5 mm above the board; its package says so in a comment, and gives `opening button`. `fab`
  prints a solid cap for it, `button-SW1.stl`, 9.5 mm across, in the very place of the shaft, and a lid of ordinary height over it all. `nihilo init`, a `Knob` and `fab --draft` show it. The page shows a flat button. `outside .. 14.9 mm` ought to be some 31 mm, and a
  `limits size` is judged by the wrong number. `switch/pec11r` has the same line. A knob wants a round hole and its height; there is no kind of `opening` for that which does not print a cap or call it a window.
- **The README's own example warns that it fails, and it does not.** REPAIRED: the number of the device's version stays when prices and sellers are cleared before the attacks; its greeting held it. `fab` of an untouched `sentinel`: "warning[R012]: `boot` breaks promises before anybody attacks the device: expect term "monitor 0.1.0" by 1s (seen:
  not received)", "help: let the device pass `nihilo sim` first". It had passed `sim`, and `sim --exact`. Again for `late-supply`. The greeting comes once after power-up, and
  the attack finds the device at work: R004 in DIAGNOSTICS says that such promises are left out, R012 blames the device. Repeated in 15 s: `nihilo redteam 'esd +8kV on usb.j.VBUS at rest'`.
- **Whoever turns a knob gets "the device does not find back to work", for a device that is well.** REPAIRED: after a loss of power or a restart the knob is tried from each of its positions, and only a device that finds back from none is blamed. `error[R004]` at `miswire usb.j.CC1 to GND for 1s`, `power-loss host at rest for 1s` and two more. `turned` is a place, not a movement: the scenario ends at -3,
  the next round begins there, and "one step back" is a step forward. After a cut supply the firmware begins at 3 minutes and the knob comes back from -3: 6 minutes (worked out from when the display read what, not traced).
  The help says "let a watchdog restart the firmware", which it had. What cures it is a scenario that first turns to the stop (`set knob.turned -25 over 500ms`) and ends at 0. Either redteam puts the
  stimuli back before it judges, or R004 says: the scenario did not begin with `knob.turned` where it began the first time.
- **A forgotten `hal_i2c_init()` is answered with wrong advice.** REPAIRED: the advice names the bus and its own call, `hal_i2c_init(BOARD_BUS, 400000)`; spi, uart, can and i2s alike. "warning[S047]: the firmware switches mcu.PC1, `bus`, .. but the pin is no output .. help: make it one before: hal_pin_mode(.., HAL_OUT)". For a pin of an `i2c`
  function it has to say `hal_i2c_init(BOARD_BUS, 400000)` first. `oled.h` does not say that the bus has to be begun either, and the error beside it says only "nothing that can be read stood on `oled`".
- **The README for an archive sent the newcomer to Rust.** REPAIRED in the text of both languages. `cargo install --locked --path crates/nihilo` was the first command of Quick start, and the archive has no `crates`; where to put the
  program was not said. The page inside the archive points 59 times to `docs/` and `examples/`, pictures too, and none of that is there: it now says so and names `nihilo explain`. Better still
  would be links that lead to the repository on the web, in the copy that goes into the archive. Nobody has tried the line for macOS and Windows.
- **Numbers and a sentence of the README were of an older program.** REPAIRED. 9 scenarios and 32 promises instead of 8 and 25, 49 files, 92 s with 9 contacts; `check` of `wifi` no longer warns of its radio module, since the template has another one.
  And the sentence that `fab` refuses `battery` for 9 V in the place of its cell: `fab --test-later` of the template as it comes writes the board, after 15 min 43 s and 309 attacks.

### Later

- `expect oled "1:00" by 64s` passed "at 830ms": the text had stood there since a minute before the press that it was meant for. The language has the cure (`at 63s { press knob; expect .. by 200ms }`), and nobody points to it. A note
  when a `by` is kept before the last event of its scenario would.
- `--draft` and `fab` into a file or a pipe write a line for every step of progress: 111 of 184 lines of the draft are `test plan: .. of 64 runs`. An agent pays for each of them. (Since then one line in ten seconds where nobody watches.) One line in ten seconds is enough where nobody watches.
- `place` of a board that is too small: "F001: buzzer.bz does not fit" names the part that came last, not how much is missing. 72 x 40 mm instead of 60 x 36 was a guess.
- `Q011`: "nobody at the jig can do `set knob.turned -25`". A hand can, like a press. So no knob is ever tested, and the jig lets a board pass without its buzzer transistor.
- The page shows a knob as a slider from -1000 to 1000: one point of the screen is five clicks. Two buttons, one click each way, would do. And the button that pulls the cable is called "Disconnect connected".
- A button that is the D and E of a knob is "knob button", and the timer's own words (`turned`, `pressed`) are nowhere explained to whoever looks at the page.
- `supply 18.97mA on average, 5.382A at most, at 155ms`: the sentence that explains it (capacitors that charge, no inductance of the cable) is in `report.md` and not in `sim`, where one is frightened first.
- `S046` greets everybody who draws on a display: "goes 20.17ms without a rest". The template gets it too. With nothing else waiting in the program it is no news.
- `M012` asks for a ring of foam at the buzzer of the template; then the template should have it, or sit closer to the lid. Its lamp lies "7.7 mm deep in a hole of 2 mm: out of sight from 7 degrees aside".
- `nihilo parts "led lumens>=1"` answers a wrong word with 170 words. The nearest five would help.
- `.mcp.json` calls `nihilo` by its bare name: it works only once the program is in the PATH.

### What was right

`help` in two groups, `explain example`, and the errors E001, E010, E040, T010: each says what to type next. `redteam first`, 4 attacks in 12 s, showed the trouble with the knob before any board was made. `dev` keeps the last good version
running after a mistake. `deploy` refuses a package whose source has changed and names the file. `order.md` can be followed without having ordered before.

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

## The toy car at a charger (examples/blind/turtle-car)

- "No motor while 5 V are at the socket" has no words in `safety`: `when` takes an act such as `set plug.there 1`, and with the plug in and no voltage there is nothing
  to promise. What helps is a part of the harness that says both at once on a net of its own (`my/plug`, `ChargerWatch`), as the blower does for its speed.
- Such a part is then broken like a cable: `watch.SLEEP to watch.VBUS` and a transistor of the board as second fault were "dangerous", though the wires of a voltmeter in the
  simulator touch nothing. A word in the package that it only looks would spare that. My first answer, `exclude watch "..."`, did harm: `watch.GATE to watch.GND` is the same
  circuit as `qno.G to qno.S`, so the real fault counted as excluded with it, and only a run with a firmware known to be bad showed that. An `exclude` of one part should never take
  a fault of another one with it, or say so aloud. What helped is one probe for each wire (`my/plug`, `Probe`), which tells what it sees on a shaft.
- It has to look behind the socket (with `usb.VBUS open` the 5 V of the plug are still on that net, outside), and at no pin of the controller (a program gone mad lifts it).
- A fault that one car in fifty squares has (a wheel that stops at the very edge of a slot) was found by the red team only as "stop" in four attacks that
  looked like four different causes, and three of them were gone with the next build. Nothing says that a device hangs by a hair. A thousand cheap runs did (`turtle-car/many`).
