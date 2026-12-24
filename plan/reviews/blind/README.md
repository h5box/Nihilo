# What blind designers stumbled over, and what their judges found

A calling freezer door on three AAA cells and a kitchen scale for jars of honey (both with the third train), and a bar of twelve lamps
for the top of a monitor with an ESP32-C3-MINI-1 (rows 40 to 66, fourth train), each made by somebody who had one wish of a few
sentences and the program, and nothing else. Below is what got in their way, sorted by whose it is.

- **A**: the program says something that is not so, or is content with something wrong. By the sixth train.
- **B**: it cost ten minutes or more. By 08:00 UTC on 25 December.
- **C**: later, and into docs/STATUS.md if it is a gap.

Whoever repairs a line writes a test that fails without it, and strikes the line here or tells me that it holds no longer.
Rows 35 to 39 come from somebody who judged the freezer door without having written any of it: the device is fit, all 14 lines of
its sheet hold, and no promise of the program was false for it.
`packages/` holds what the designers had to make themselves: take what is useful, after a second reading of the datasheet it names.
The letters that the eye in `world/honey-bench` reads by, `face.h`, are drawn from DejaVu Sans and left out here.

| | | what | how to see it, what is expected | whose |
|---|---|---|---|---|
| 1 | **A** | **A converter of 24 bits is solved with a tolerance larger than its signal, and nobody is told.** | `scale/`, with 90d4e7fd: 500, 502, 1000, 500, 0 g on the bar give 503, 503, 998, **482**, **-12** with `sim`, and 499, **499**, 999, 498, 0 with `sim --exact`. A gram is a microvolt; the solver allows 1 mV. Expected: the package says how finely a pin reads, the solver keeps to it on the nets that lead there in both ways of running, or `sim` says that it does not. | `reader-sim` |
| 2 | **A** | `explain workflow` and AGENTS.md promise a "reversed supply"; a device on cells of class `battery` gets 21 attacks on its supply and none of them is that. | An attack "cells the wrong way round" for every part of class `battery` whose cells a person puts in, or a line "not tried: .." | `power-physics` |
| 3 | **A** | One word turns the attacks off: pads for the wires of a harness in `class connector` got 58 attacks, 22 of which broke something; in `class other` none, and all was green. | R009 lists such pads: "wires: 4 pads that a harness is wired to, not struck, because its class is `other`" | `power-physics` |
| 4 | **A** | **The registry's own CS1237 cannot be made**: `check` and `sim` are green, `fab` says F019, the dot at pin 1 is 0.107 mm from a pad. | `fab --draft` in `scale/`. Expected: one test takes the footprint of every package alone through the rules of the factory (pads, holes, dots, letters, solder mask). | `parts-motion` the part, `parts-base` the test |
| 5 | **A** | A chip was called "12nF" in the parts list, the order sheet and the placement table: the first `param` of a part is its value. | A part with a fixed `mpn` keeps its name; `check` says so where a `param` would take it away. | `parts-base` |
| 6 | **A** | The `fitting` text of a part that the assembler solders is dropped without a word, and its `accessory` is bought for nothing. | A warning in `check`. | `parts-base` |
| 7 | **A** | A watchdog that bites every 8.1 s all through a scenario is not mentioned; "passed .. core busy 0.3 %". | A warning "mcu was reset by its watchdog at 8.1 s, 16.2 s, .." unless the scenario expects it, for every chip. | `runtime` |
| 8 | **A** | The strength of a solid with its load the wrong way round looked better (2.7 times) than the right way round (1.1 times). | One line that says where it gives way to: "the edge at y = 0 sinks by .." | `solids` |
| 9 | **A** | A solid has no place in the device, so nobody says that it goes through the board, the case or another solid. | Say so in the output now; a `place` for solids and a check afterwards. | `solids` |
| 10 | **A** | Names of parts stand in the slot of the board, over nothing; F019 finds only letters that an edge cuts. | The room of the letters ends at every opening of the board. | `placer` |
| 11 | **B** | Nothing about deep sleep, though the model of the CH32V003 can do standby and its own wake-up. A year on three AAA cells needs 10 uA; `hal_idle()` takes 1.7 mA. | `hal_sleep_deep(ms)` for all chips, with what survives it, in `explain hal`; the clock of `hal.h` goes on right after it. | `cortex`, for every chip |
| 12 | **B** | `expect` cannot read a display. "Nearly the whole wish is about what stands on the display"; the designer wrote an eye of 250 lines. | `expect oled "500 g"`: the display's model knows the font of its driver, in its sizes. | `parts-io` |
| 13 | **B** | A scenario cannot say that it expects a fault of a part: a broken wire of the bridge lets it fail by itself. | `expect fault adc ".." by ..` | `runtime`, the words `machine` |
| 14 | **B** | A memory cannot be given contents, and scenarios share no beginning: five lines and 6 s of calibration stand at the head of twelve scenarios. | `at 0s set mem.image "file"`, or a `before` block. | `machine` |
| 15 | **B** | A printed part that is too weak forbids `sim`. | What does not touch the circuit does not stop the simulation. | `machine` |
| 16 | **B** | The red team judges most attacks by the first scenario; with one of 26 s it needs 28 minutes, with one of 11 s 10. Only the output says so. | Name the judge in the source or take the shortest that holds all promises, and say it in `explain`. | `power-physics` |
| 17 | **B** | How far a stimulus may range, and what the attacks make of it: 3 to 4.95 V gave seven times R007 "simplify the circuit", -4.95 to 4.95 V is right. | Two sentences on the page, and "widen the range" in the help. | `power-physics` |
| 18 | **B** | The production test cannot test the one sensor that matters: "nobody at the jig can do `set magnet.gap 60mm`". Anybody can hold a magnet. | A stimulus may say in words what a person does, as a button has `press`. | `power-physics` |
| 19 | **B** | What the test of the finished board is worth (40 and 46 % of the mistakes) is said last, after half an hour. | In `fab --draft` as well. | `power-physics` |
| 20 | **B** | P004 "BUS_SCL rises in 49.39us": it timed the supply that came up. | Time the bus, not the supply; say it in `check`. | `power-physics` |
| 21 | **B** | The red team is silent for minutes while it watches the undisturbed device. | A line as soon as it begins, and how far it is. | `power-physics` |
| 22 | **B** | C035 "does not fit inside the edge", with numbers by which it fits: at a rounded corner more room is wanted. Twice, 15 minutes. | The rule and what is missing, by name. | `parts-base` |
| 23 | **B** | No example of a whole package. `pad 1 tht circle 2.8mm` wants its diameter twice; `accessory` is refused inside `source`, where the page has it. | One complete package on the page, with pads, source, accessory, limits, tests. | `parts-base` |
| 24 | **B** | C032 says that 58 x 88 x 29 mm do not fit into 90 x 60 x 30 mm. Turned round they do. | Turn it, or say that it is not turned. | `parts-base` |
| 25 | **B** | `explain PACKAGE` leaves out the middle of a window, the placing angle and, for memories, the price. | As in `--json`. | `parts-base` |
| 26 | **B** | A price on a part of class `test-point` is left out of the cost without a word. `cost` holds although plastic counts as material only. | One line: what the sum leaves out. | `layers` |
| 27 | **B** | `keepout` says "no copper at all", but the copper of the other side stays. | Say which sides, or let one choose. | `layers` |
| 28 | **B** | `check` takes 24 to 43 s with two solids under load, each time, and so does everything that calls it. | Keep the result in the cache. | `solids` |
| 29 | **B** | The holes for the sounder lie 6.8 mm above it, over a wide cavity: 9 to 19 dB less, by the designer's own arithmetic. | A hint, as a button that lies too deep gets a plunger. | `solids` |
| 30 | **B** | No cells and no holder, no bare piezo and no way to drive it loudly, no Hall switch with its magnet, no lamp that reaches the lid, no bridge to weigh with. | `packages/` has one of each. | `parts-power` cells, `parts-io` piezo and lamp, `parts-motion` Hall switch and bridge |
| 31 | **B** | The model of the CS1237 leaves out that its filter needs three results to settle, 75 ms at 40 a second. | | `parts-motion` |
| 32 | **C** | "5.349 A at most", printed without a word: the capacitors behind the socket at plug-in. | Say when, and what it was. | `runtime` |
| 33 | **C** | No door for the cells, no pocket for a magnet, no mark on the outside of the case ("plus", "magnet here"), nothing but a board inside it. | | `solids` |
| 34 | **C** | "Stuck" for a promise that was written too tight. | | `power-physics` |
| 35 | **A** | **The test of the finished board puts good boards with the bad ones.** Its first step wants 504 to 643 kohm; in the program's own simulator a good board reads 276 kohm after 1 s, 1.1 Mohm after 5 s, 3.46 Mohm at rest: 22 uF fill through the diode of a transistor. `explain fab` says "a step stays only if all good boards pass it". | A step whose reading still climbs says when to read, and its limits hold from then on; if that takes too long, the step goes. Test: a diode, a capacitor, a contact. | `power-physics` |
| 36 | **B** | Pins that float in deep sleep cost nothing: with `HAL_IN` for `HAL_IN_PULLDOWN` on every free pin of the CH32V003 the simulation still says 16.37 uA. The project ch32fun measured some 100 uA. | An input that hangs between the levels takes current, asleep as well, and `sim` names the pin. First the CH32V003, together with row 11. | `cortex` |
| 37 | **B** | No step of that test measures what the device draws asleep, on which a year on batteries depends, and nobody says so. | A step where a scenario promises less than 1 mA, or a line "not tested: the current asleep". | `power-physics` |
| 38 | **B** | A printed `solid` is missing from the cost, which only docs/STATUS.md says: with a block of 484 g the device still costs 3.82 USD and `limits cost` holds. | Count it as base and lid are counted. | `solids` |
| 39 | **C** | In the model the wake-up timer of the CH32V003 counts while the core is awake; the manual does not say whether it does. | Into docs/STATUS.md, among what is assumed. | `cortex` |
| 40 | **A** | **The antenna of a module stands out of the housing, and `limits size` is content.** A bar of "113.6 mm" is 117.0 mm long: the lid has a notch, and 3.4 mm of bare antenna look out of it. | `place mcu edge right at 7.5mm` with an `enclosure`, `fab --draft`. The size counts everything that stands out, and a line says what does; an error where nobody asked for it (sockets and buttons are asked for). | `solids` |
| 41 | **A** | Lamps draw the average of their current. The datasheet of the WS2812B-V6 switches 12 mA per colour on and off 2000 times a second: twelve of them take 432 mA for 41 us, not 56 mA all the time. Behind a current limit their supply collapses, and nothing says so. | The peak stands in the package and `check` adds the peaks up against the limit in front of them; pulses in the model if they cost no pace, else a line in docs/STATUS.md. | `parts-base` |
| 42 | **A** | The language reference feeds a WS2812B, 5.3 V at most, from `usb.vbus`, which may have 5.5 V, and `check` says nothing. The sample does the same. | What a socket may bring stands in its package; C004 compares with it. | `parts-base`, the page `machine` |
| 43 | **A** | "Recovered" for a bar that logs on to the computer again and again, as `hal_usb.h` advises. A laptop that sleeps looks the same to it, and some wake up from that. | `pc.asleep`, a call that tells sleep from loss, the advice in the header, a scenario in the test of the driver. | `parts-io` the computer, `esp32` the driver |
| 44 | **B** | A chip without a mark for pin 1 passes `check` and `fab`; only a table in `order.md` says "no dot is printed for it". | A warning for every part of more than two pins that differ. | `parts-base` |
| 45 | **B** | A boot key can neither be tested nor left untested: `redteam` asks for a scenario (R004), and the scenario fails with S002, "waits for a download". | S002 is a note where somebody holds the key. | `esp32` |
| 46 | **B** | "Current limit" cannot be said: a load switch as `ldo` gets C024, as C code it reacts at its next wake, 2.7 A for 100 us. It took an `nmos` with a gate voltage computed backwards. | `limit` for the element `switch`; the load switches of the registry use it. | `reader-sim`, then `parts-power` |
| 47 | **B** | A switching regulator makes `sim` 150 times slower without a word, and that decided the circuit: a linear one that makes 0.5 W more heat. | All converters average unless `--exact`; when a run is slow, one line says which part takes the time. | `cpu` |
| 48 | **B** | The production test has nothing for a device whose only port is its own USB: 27 % of the mistakes. "Nobody at the jig can do `send pc`", though a computer and the cable lie there. | `test.py` opens that port as it opens an adapter. | `power-physics` |
| 49 | **B** | `redteam` turns every stimulus of the harness, also one that no scenario uses, such as `BenchLoad.shorted`. | Only stimuli of parts that stand for the world the source describes; name those left out. | `power-physics` |
| 50 | **B** | The words `redteam` knows are listed by a full run of ten minutes. | `redteam --list`, and in the answer to a wrong word. | `power-physics` |
| 51 | **B** | "stimulus host.connected at 0: ldo: 194 C, take a larger part" named the victim; the test load held the supply down since the plug had been pulled. | "V3V3 has hung at .. V since then" | `power-physics` |
| 52 | **B** | "The firmware drives mcu.IO21, which leads nowhere" under failures that have nothing to do with it; the ROM talks there while the chip starts. | Only where the pin has to do with the promise. | `runtime` |
| 53 | **B** | S006 "EN left the guaranteed level" for an EN tied to the input of the same chip. | No word where a pin follows its own supply. | `runtime` |
| 54 | **B** | `pair USB_DP USB_DM 90ohm`, the line of the language reference, ends in an error: 0 of 87 mm laid as a pair. | For edges as slow as 12 Mbit/s a warning; the page says from which rate on it matters. | `layers` |
| 55 | **B** | C006 "nothing feeds VGUARD" with 470 ohm, content with 100 ohm; C004 takes the range of a load switch and not its input; an output that only pulls down has to invent `vih` and `vil`. | The bound in the message and in `explain`; the input's range; no levels for such an output. | `parts-base` |
| 56 | **B** | The order sheet advises 5 pieces first, and with `quantity 5` the program refuses: F030, 23.22 USD at 5 pieces against 9 USD that are meant for 40. | Both numbers in one sheet; `limits cost` holds for its own quantity. | `layers` |
| 57 | **B** | `fab --draft` is silent for more than two minutes. | A sign of life, as the red team has it. | `placer` |
| 58 | **B** | `parts "load-switch"`, `"ldo"` and `"capacitor 22uF"` find nothing, though the registry has all three. | Found by class, by word of the `brief`, by value. | `parts-base` |
| 59 | **C** | "We have a box of them" cannot be said: 2.75 of 8.93 USD are for modules that lie there. | | |
| 60 | **C** | An antenna in air, but inside the housing, cannot be drawn: neither a recess in the edge below a part nor a cut-out. | | `solids` |
| 61 | **C** | "Stands on the monitor" has no words: no foot, no clip, no thin wall in front of a light. | | `solids` |
| 62 | **A** | `--wave` without `--exact` draws an edge of 1 us as a slope of 1.2 s: a picture that is not so. | `nihilo sim held-at-start --wave mcu.IO9` on a key that is let go; `--exact` shows it. A change that the circuit makes at once belongs into the record as such, with the value before it. | `runtime` |
| 63 | **B** | "Recovered" after a bad contact in the data wires of USB is true only as long as the program still tries: 30 s after plug-in. At 35 s the bar stays mute until somebody pulls the plug. Every attack comes early in a run, and nobody says when. | The time of each attack in the report ("at 1.2 s"); one contact per connector attacked again at the end of the longest scenario. | `power-physics` |
| 64 | **B** | 8 kV into CC1 are "unharmed", though the table beside it shows 7.27 kV on a resistor that its own package rates 75 V. | A part whose limit is exceeded in the table is named in the verdict; what resistors bear for nanoseconds comes from a maker's paper or is called unknown. | `power-physics` |
| 65 | **C** | The heat of "next year's radio" is missing from the housing, because the designer could make it only as a load of the harness: 59 C inside instead of about 70, where PETG gives way at 69. | A load that stands for something on the board says where its heat goes. | |
| 66 | **C** | A terminal that echoes sends the answers of the device back as lines, and the bar stays lit: no line of `hal_usb.h`, no template says "open the port raw". | One sentence in the header and in the page of the computer. | `parts-io` |

The light bar was judged by somebody who had written none of it: fit, all nine lines that must hold do, no false green on it. Rows 40 and 41
become one on a copy that is changed a little: with `size 114mm` the bar of 117.0 mm (119.8 with its cap) passes, and without the capacitors
at the lamps "3.3V..5.3V" is kept where ngspice has 2.4 to 2.8 V. The judge met rows 40, 44, 45 and 56 again without having read them.

What both praise: `check` in milliseconds and `fab --draft` in a minute, "what was seen" at every broken promise, models that name the
paragraph of the manual that a program breaks, attacks at the ends of what datasheets allow, and an order sheet that says what nobody
has verified. The scenarios found every fault of their firmware.
