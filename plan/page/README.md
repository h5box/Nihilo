# A page on which one can press the button

`examples/sentinel` in a page that opens on a phone: its case, its button, screen, lamp and tone, the firmware as it is flashed. One presses, blows warm air at it,
pulls its plug, hangs it on a wall or puts it into a fridge. It judges nothing, it shows what a product would be like (NEXT.md, 6.1).

**`nihilo view --page -C examples/sentinel` makes such a page of any device now, and the files of this sample are gone** (`git show 0e7fe6d7b:plan/page/` has them). What stands
here is what was learned by making it.

It was made by hand on 26 December: `src` turned the C of the simulator and the drawing of `nihilo view` into what a page can load, `out` was the page without
the three files that are made (simulator, shapes, first message), `test/play.mjs` played with it like a visitor.
What the page takes from the source by itself and what still had to be said by hand stands in the last table.

A second page made by hand, for a thing that moves: the toy car on a desk, in [car](car/README.md).

What its first visitor found within the hour: "mute", which ends an alarm, did not end a beep that one had asked for. None of the
seven scenarios had asked for that. It was the firmware, not the page.

## The simulator on the page

It is the C of the native simulator with the firmware as it is flashed, compiled for wasm32 by `src/build.py` (26 files,
590 KB). `src/host_page.c` stands in the place of `host.c`, `src/page.c` takes `serve.c` in as it is, gives the page one
turn of its loop at a time and lets it read net, tone, lamp and picture without side effects.

Pace, in Node 22 on one core of a busy machine, shortest of 12 rounds.
"Worst moment" is the slowest 50 ms.

| what | whole run | worst moment |
|---|---|---|
| the sentinel as it is, `beep` | 1.7 times the clock | 0.3 to 0.5: the tone; 0.5: the supply coming up |
| a copy of the device without its power section and buzzer (1 and 2 below) | 26 | 1.8 at the start, 2.1 when the display gets a new picture |
| the same with `src/plain_circuit.c` (3 below) | 123 | 8.2 at the start, 15 when the display gets a new picture |

### What was made simpler

1. **Buzzer, its transistor, diode and capacitor -> the bare net of the timer.** The page reads period and duty from the edges at
   the pin and plays that tone. Before: 0.3 to 0.5 times the clock while it sounds (5.6 million units of work in 50 ms), after:
   as fast as silence. Nothing that one hears is different: frequency (2700 Hz) and rhythm (200 ms in every second) are the
   firmware's; loudness and timbre were never computed.
   *How the program could know:* `class sounder` (registry/sounder/mlt8530/package.nhl) with `through P N`, driven by a
   transistor whose gate hangs on `mcu.pwm(tone)`: nothing but the sounder and its helpers hangs behind that gate, and no
   input of a chip looks at those nets. So everything behind the gate can go.
2. **USB source, its detection, clamp, regulator, input capacitors -> two ideal supplies that are switched together.** Before: 0.5
   times the clock from 150 to 250 ms after plugging in. After: no cost. Different: the real device wakes 155 ms after the plug
   goes in (the source looks for the resistors at CC first), the page's at once; the page waits these 155 ms by itself. Dark
   within 1 ms instead of some ms when the plug is pulled: nobody sees that.
   *How the program could know:* the net has a fixed voltage in the source (`net V3V3 3.3V`), it comes out of a part of class
   regulator, and no scenario of the page touches anything between plug and that net.
3. **circuit.c and its generated solvers -> `src/plain_circuit.c`**: every net has the voltage that its resistors, switches, diodes
   and outputs give it in steady state, 100 ns after a change; no capacitors, no curves, no statistics. Before 2.1 times the
   clock while the display is written (I2C keeps its edges, and each edge was solved, measured for crests and booked),
   after 15. Same text at the terminal, same pictures, same tone.
   *How the program could know:* nothing with a coil, a motor, a converter or a sine is left after 1 and 2; what
   remains are pull-ups, resistors, a lamp, a contact and logic inputs. Nets whose capacitors matter for a level (a
   slow bus, an RC reset) would have to be kept: that follows from R times C against the shortest time between edges.
4. `rtx`, `rrx` stay, clamps (`dtx`, `drx`), header and bleeder are gone: nobody touches the serial link on the page.

### What was made simpler for the eye

The bodies come from the page of `nihilo view` (`src/meshes.mjs`), so case, holes, button, board and parts have their true sizes.

5. **All corners of the drawing -> what can be seen from outside** (`visible()` in `src/scene.mjs`): the device is looked at from 420
   directions; what is in no picture is left out. 41 900 triangles before, 32 700 after; file 0.64 MB. Nothing one sees is
   different. *How the program could know:* exactly like this, it needs nothing but the drawing.
6. **Splinters of the drawing -> even triangles** (`weld()`, `cover()`, `even()`): sums and cuts of bodies leave triangles a few
   micrometres thin; on the screen they became dotted lines and specks. *How the program could know:* from the triangles alone.
   Cheaper still where the bodies are made: hand out each flat face as an outline with holes.
7. **Things inside the case are drawn only where an opening lets one see them** (`through()` in `out/stage.js`), for the same reason.
   I wrote window, vents, holes, slot and socket by hand; *the program knows them:* they are the `opening` lines of the packages.
8. **Light: worked out once, not in each picture** (316 looks from the directions of window, room and lamp, on the graphics card, in
   the first second), so that a picture costs one pass over the bodies, however soft the shadows. Not measured on a phone. *How the program could know:* no device is needed for it.
9. **Sharp edges -> edges broken by 0.35 mm**, as those of a printed or moulded case are. Seen: it looks like plastic and not like a
   drawing. *How the program could know:* every edge between a flat outside and a wall; the radius from the way it is made.

### What I had to say by hand, and where it already stands

Source is `examples/sentinel/hw/main.nhl`, packages are below `registry/`.

| what | by hand in | who says it already |
|---|---|---|
| which part is the button, and how it is pressed | `sentinel.json` knobs (`src/setup.py`) | main.nhl:50 `mcu.in(button) -- sw: Button`; switch/ts1187a:11 `stimulus pressed 0 0..1` |
| where the button is | `BUTTON` in stage.js | switch/ts1187a:37 `opening button`; the view's model has it as body of kind `plunger` |
| how far it goes down (0.75 mm), how it feels | `TRAVEL`, spring in `step()` | nobody. The data sheet of a switch gives travel and force: a line in the package would do |
| where the screen is, how large, how deep | `SCREEN`, `WINDOW` | view/model.rs:29 `screens` of the model; display/oled-096:56 `opening window` |
| colour of its dots | `inkOf` | nobody (the package says SSD1306, not white, blue or yellow): estimate, a cold white |
| which net makes the sound, where it comes out | `sound: [mcu, PD2]`, `HORN` | main.nhl:56 `mcu.pwm(tone) -- buzzer.drive`; sounder/mlt8530:8 `class sounder`, :42 `opening sound` |
| timbre of the buzzer | sound.js | sounder/mlt8530: resonance 2.7 kHz; the rest is made up |
| the lamp and its colour | `lamp: dled`, green in the shader | main.nhl:51 `dled: Led(green)`; led/indicator:7 `param color`; `lights` of the view's model has place and colour |
| what the air does to it | knobs `temperature`, `humidity` | main.nhl:41 `env: Sht40`; sensor/sht40:17 and :18, both `stimulus` with range and unit (humidity is a fraction, not %) |
| the plug, where it goes in | `SOCKET`, shape in shapes.js | main.nhl:75 `host: UsbHost`; world/usb-host:16 `stimulus connected`; main.nhl:89 `place usb.j edge bottom`; connector/usb-c `opening plug` |
| that it wakes 155 ms after the plug | `wakes` | nobody says it, the full simulation shows it: run it once and measure |
| colour of the case | `COLOURS` | `enclosure { color }` may say it (LANGUAGE.md:305); this source does not |
| what is on the serial line | `terminal: term` | main.nhl:77 `term: Terminal` |
| that heat ends in an alarm which the button stops | the ring around the button | the scenario `too-hot` in main.nhl tells the whole story: stimulus, sound, press, silence |
| wind, breath, fridge | `breeze()` in sentinel.js | nobody. A stimulus called `temperature` or `humidity` can get these gestures in every device |
| desk, wall, cup, pencil, switch | shapes.js | nobody; the same props fit every device, chosen by its size |

What a page from one command would still need from a person: nothing for the device itself, one sentence for the visitor.

### Found on the way

- The display lies 3.2 mm below the top of the lid. Whoever looks at it from 45 degrees does not see its lowest 2.7 of 10.9 mm (3.2 mm
  less the 0.5 mm that the window is larger), from 30 degrees not the lowest 5 mm, and there the firmware writes HOT. The page looks
  down at 74 degrees. A display closer to the lid or a slanted edge of the window would help the real device.
- The knob for humidity is a fraction from 0 to 1, a visitor thinks in per cent.
- A spring worked out in steps of a whole picture flies apart on a slow computer: steps of 3 ms.
