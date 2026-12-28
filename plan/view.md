# One page for people, one command

What the owner wants, 27 December: the words had become too many. Whether something is right is what `nihilo sim` says, and there is no second word for it. What people look at is
one command that writes one page with one face for everything, whether it is a small device or a whole robot: the picture in three dimensions on the left, what one can do on the
right. Taken apart, the board, the heat, a run, the numbers, touching it: all in there and kept up in one place. Scene and panel can be made one's own. And it has to be thought of
now that a brain on Linux, cameras in the scene and real devices will be joined to it, by WebSocket and later by WLAN.

## Few words

| | today | from now on |
|---|---|---|
| the agent asks whether it is right | `sim`, `watch --judge` | `nihilo sim` |
| somebody works on it, and it is looked at and touched meanwhile | nothing | `nihilo dev` |
| the same page as one file, to give away | `view`, `demo`, `watch`, and the film of `sim --frames` | `nihilo view` |

- **`nihilo sim` judges machines of any size.** `nihilo sim squat` plays a machine in full if that is a matter of minutes. If not, it plays the whole with joints of a few numbers and then,
  in full, the hardest seconds of the joints that were pressed hardest, and gives one answer: passed or not, which joints were judged in full, and why the others need not be. `--whole`
  plays everything in full, however long that takes. The plans of `watch.toml` become scenarios as all others are.
- **`nihilo view` writes `build/view.html`.** One file, no network, nothing to install.
- **`nihilo dev` serves the same page** and joins it to whatever is there: the source while it is written, the full simulation, a brain, a device on the table.
- `demo` and `watch` go. Whoever still types them is told the new word. What they can do is not lost: it moves into the page. `small` stays for whoever builds Nihilo; `view` makes the
  small form by itself.

## `nihilo dev`: hardware written as front ends are

An idea of the owner, 27 December. An agent writes a page for the web so well because it sees what it has done a second later: it saves, the page is there anew, and what went wrong
stands in the terminal and in a picture. Nihilo has all the pieces of such a set of tools, but for the one that keeps running:

| front end | here |
|---|---|
| `npm create`, the scaffold | `nihilo init` |
| `npm install`, the lock file, the registry | `nihilo add`, `nihilo.lock`, `registry/` |
| types and lint | `nihilo check` |
| **`npm run dev`** | **`nihilo dev`** |
| the tests | `nihilo sim`, then `redteam` and `faults` |
| `npm run build`, deploy | `nihilo fab`, `nihilo deploy` |
| the browser, in which it all runs | the simulator |

It watches sources, firmware and packages. After every save each step says what it has as soon as it has it, and the page changes where it stands, without being loaded again:

| what was changed | what is there anew | measured on `examples/sentinel`, 27 December, on a server of four cores with three to seven times as much to do as it can |
|---|---|---|
| anything | complaints of `check`, at the part or the net that they are about, in the page and in the terminal | 0.3 s |
| a line of the firmware | the run | 1.9 s |
| the value of a resistor | the run | 4.0 s |
| a part more | the run | 5.2 s |
| the simulator for the first time | | 16 s, then it is kept |
| a shape, a part, a place | the scene; the board as soon as it is laid out, in the background | open |

- **Where one was, one stays.** Whatever has been pressed and turned is done again in the new device up to the same second, so that nobody begins from the start after every change.
- **Nothing old looks new.** What has not been computed anew is grey and says so. A source with a mistake leaves the last one that worked on the page, with the mistake above it.
- **The agent sees what the person sees, and never has to guess whether it is old.** It starts `nihilo dev` once, in the background. After each edit it runs `nihilo dev` again in the same
  directory. One is running there already, so this one starts nothing: it waits until everything that has been saved runs, or has failed, says how it is, and ends, with 0 if it runs and with 1 if not.
  The first one looks at the files before it answers, so nothing that was saved before the question is missing. In at most forty lines, for an agent pays for each: what `check` says, as `nihilo check`
  does; the second at which it is, and what had no place in the new device; what the terminals have said since the last time somebody asked; what one would see, hear and feel from outside, which
  is lamps, displays, tones, joints and what is hot; what people have pointed at since; and where the picture is. `build/dev/now.json` holds the same as an object, `build/dev/now.png` the picture
  of the device as it stands, drawn from the scene of the page by our own rasterizer, without a browser.
- **A person points, the agent knows what is meant.** A click on a part, a net, a joint or a place of the case, and a sentence to it: "this is too high". It goes to
  `build/dev/notes.json` with the name in the source, its file and line, and stands in the next answer. That is worth more than any menu in which people move things themselves: the source stays
  the only truth.
- It judges nothing. What it shows is quick; `sim`, `redteam` and `fab` say whether something is right, and the page shows which of their verdicts are older than the source.

## The page

Left the scene, right the panel; on a narrow screen the panel below. The same for a thermometer and for a body of 32 joints.

| in the panel | what it does |
|---|---|
| **What is in it** | machine, unit, board, part, as a tree. One click goes in: the rest fades, and the panel is that of what was chosen. A click in the scene does the same |
| **Take apart** | a slider from whole to exploded, a cut through it, each shell on and off |
| **Board** | copper, parts, one net from end to end, what a part is and costs |
| **Heat** | colours on board and case, with the scale and the limit of each part |
| **Run** | scenarios to choose, play, stand still, slower and faster; buttons, plugs, sliders for whatever the world can do to it; pull at it with the mouse; the stop |
| **Numbers** | curves of whatever is chosen: a joint, a net, a supply, a temperature. Several under one another, one time axis, together with the picture |
| **What is verified** | promises, attacks, cost, and what nobody has verified |

At the top stands where the numbers come from, always, in plain words:

1. **computed in the page**, quickly, for looking only: small forms of boards, joints of a few numbers;
2. **recorded**: a run of `nihilo sim` in full, with its verdict;
3. **live**: by the wire below, from the full simulation, or from a real device, which has a colour of its own so that nobody takes the one for the other.

**Nobody writes a panel.** Whatever is shown on the right comes out of one description of what is there: the first line of `nihilo step` ([docs/STEP.md](../docs/STEP.md)) has it already, with
stimuli and their ranges, joints, terminals, nets and values. A button is a button because the package says so. So a device that nobody has thought of has a panel.

**Whoever wants another one writes `view.toml`** beside `nihilo.toml`: which panels in which order, what is in them as a slider, a button, a curve or a number, names in one's own
language, ground, light and background, and places from which to look. The page has a mode in which one drags, hides and names panels, and gives that file. What is not named stands
under "more" and is never lost silently. Things that a robot touches, a table, a cup, a step, belong into the source, for the simulation has to know them.

## One engine

There were five drawers, each written for one page: `crates/nihilo/view/stage.js`, `crates/nihilo/demo/stage.js`, `crates/nihilo-motion/page/film.js`, and those of the two samples below
[page](page/README.md), some 5000 lines. They have become one, `crates/nihilo/page/scene.js`, but for the toy car on its desk, whose light and paper are made for that one page. It is our own, WebGL2 without a library, because everything it needs has been written and tried by now, it adds about a
hundred kilobytes to a page that has to work without a network, and no program of others is needed at run time (CLAUDE.md). A sixth one is not begun.

| from | what |
|---|---|
| `view`, the ground on which the rest stands | shadows worked out anew for each picture, and softer while nothing moves; the board with its thousands of details, choosing with a click, exploded view, cut, heat, curves |
| `film.js`, `watch` | many bodies that move, going along with a machine, a hand that pulls, the engine in a worker |
| `demo` | materials, displays that shine, sound, buttons and plugs. Its light stays behind: it looks at a scene that stands still some hundred times, and would have to begin anew with every step of a robot |

It has to hold: 60 pictures a second for a body of 32 joints with its boards on a laptop without a graphics card of its own, 30 on a phone of three years ago, first picture within two
seconds, a page below 10 MB. Measured with a slowed processor in the test, and on a real phone as soon as somebody holds one against it.

Measured on 28 December 2026 with a browser that draws without a graphics card, four cores, while somebody turns the view all the time:

| page | 1280 x 800 | 360 x 740 | 360 x 740, processor slowed 4 times | first picture | with the processor slowed 4 times |
|---|---|---|---|---|---|
| `examples/skeleton`, 32 joints | 41 pictures a second | 60 | 58 | not measured | not measured |
| `examples/blower`, 186,000 triangles, 3.1 MB | 17 | 33 | 27 | 1.6 to 2.0 s | 3.5 s |

So the body of 32 joints misses its 60 on a wide window, and the blower everything but the 30 of a narrow one. Nobody has measured a real phone or a graphics card.
Measured again later that day with the processor slowed 4 times, seven openings each: the blower had its first picture after 3.2 s, and after 2.8 s since its bodies are put
together without an array for each vertex while the programs of the card are compiled. Two seconds are still missed there; most of the rest is the card that is not there.

The bodies are moved by `rt/nh_bodies.c`, ours as well, in the page as in the simulation. What it lacks for scenes, whole shapes that touch and a cup that is gripped, comes there and is held against
MuJoCo.

## The wire

`nihilo dev` opens one WebSocket, the one over which the page learns of changes, too. Pages, brains and devices all speak the same messages, those of `nihilo step`: what is there, what to do, what was heard. So a brain that walks
the simulated robot walks the real one without a line changed.

    page (person) ──┐
    brain (Linux) ──┼── nihilo dev ──┬── the full simulation
    another page  ──┘                ├── the quick one
                                     └── a device: USB first, WLAN later

- **Text** for what is there and what to do, **binary** for rows of numbers (up to 200 a second) and pictures of cameras, each with the time at which it was taken.
- **Two kinds of time.** By the clock: nobody waits for anybody, as in life, and the page says how far behind it is. By steps: the simulation goes on when the brain has answered, so that
  a slow brain gets the same result as a fast one; that is how one trains and how one tests.
- **It listens on this computer alone**, `--lan` opens it to others. The address has a word that is made anew each time, and the server looks where a page comes from: otherwise any page
  in the browser could move the robot.
- **A real device is looked at, not moved**, until a person holds the button that allows it. One commands at a time. Whoever commands and falls silent is no commander any more, and then the
  firmware does what it does without orders. The stop always gets through. None of this replaces the wire of the emergency stop.
- A page that was opened as a file joins the wire as well, by the address that the command prints.

**Cameras.** A camera is a part with a lens: angle, pixels, pictures a second, where it sits on which link. The engine of the page draws what it sees, and without a page our own rasterizer does,
slowly. The picture goes to the brain with its time. It is for trying whether a brain works, not a photograph: noise, blur and light are made up, and the page says so.

**A device joins** by a small library in its firmware that says what is there and hears what to do, over whatever carries bytes: a serial port, USB, later a WLAN socket. The same library runs in
the simulated device, and is tested there.

## A real device

Decided on 28 December. The first step, the library `firmware/live` and the reader against the simulated port, touches no real board. **Before the first real board is connected its owner is asked.**

    use firmware/live                      # in the source of the device
    live_row(&on_cable, values);           // in its program, as often as it likes
    nihilo dev --device /dev/ttyACM0       # the page, the wire and a brain as before

**What joins.** The board says who it is, the names and units of its numbers as `rows` has them, and the sum over its own program, which is written into it when it is linked. If that is what
`build` makes of the source, it may be ordered. If not, the page says "this board runs another program" and only shows it. Frames stand between
zero bytes, each with a checksum of 16 bits, so a plug that is pulled costs one of them. For brains and pages it stands beside the simulated device on the same wire: `real` in the first message, `real volts V3V3`
beside `volts V3V3` in `rows`, see docs/DEV.md, "A real board". What is asked of the simulation, `restart`, `play` or `set`, never reaches the board.

**Who may move it.** Looking on is free. For an order to go out all three have to hold at that moment, and nothing is kept for later:

1. A person holds the button of the page, or its key, on the computer that has the cable. No program can press it: `nihilo dev` gives the word for it to that page alone. A guest by `--lan` only looks.
2. One guest commands, as on the wire today, and has said something within the last second.
3. The board runs the program of the source, and answers.

A walk of an hour needs another rule than a hand on a button. It comes later, and then the owner says which.

**Letting go stops it.** While all three hold the board gets `alive` ten times a second. When one ends it is told so at once, and in case that is lost too: 0.3 s without `alive` are enough. A page
that is closed, put behind another one or no longer connected has let go. Then the *firmware* does what it does without orders, `safe damp` or `safe coast` of its joints, and the simulation can try exactly
that before there is a board: from letting go to the last order that is obeyed 50 ms, with a dead computer 350 ms. This is not the emergency stop, which has a wire of its own and works when everything here has failed.

**When the cable goes.** The board stops as above. The page keeps the last numbers in grey with their age, a guest that waits for a `step` gets an error and not old numbers, and orders are refused, not queued. When
the board is back it begins with its first frame. What was done to it is *not* done again, as it is with a simulation after a save: everybody looks on, and the person has to let go and press anew. The
same holds after a reset, which the count in the first frame tells, and after a save, for then the board has the program of before.

**Beside the simulation.** The simulated twin runs on by the clock and gets the same orders at the same time. The page draws both, the real one in its own colour, by the same names. It judges nothing:
the two part in time, because nobody tells the simulation who has pushed. A run is kept in `build/dev/real`, orders and rows with their times, and `nihilo compare` holds it against a new
simulation with the same orders from the pose at the beginning, by `tolerances.txt`, as it does with other records today. What a board says is what its *program* believes; a sensor that is mounted wrong
agrees with itself. The page says so beside the curve.

**How we know that it is right, without a board.** The library runs in the simulated chip, and its serial port goes through the same reader as a real one: what comes out is held against `volts` and
`angle` of the simulation. The cable is pulled at every byte of a frame, the computer dies, the button is let go, broken bytes and a flood come from both sides: each time the board has to be without orders after 350 ms, measured at
the simulated circuit. On an operating system a pair of pseudo terminals stands in for the port. Until a real board has done it, docs/STATUS.md says "never seen on a real board".

**What it costs**: 2.4 KB of flash and 200 bytes of memory beside the buffer on a CH32V003. No waiting: what does not fit is left out and counted. At 115200 baud eight numbers 200 times a second.

**Left out at first**: WLAN (the same frames in a WebSocket, but then anybody near may try), a new program for the board (that is `fab` and the programmer), pictures of a real camera, several boards at a time.

**Decided** (coordinator, 28 December)

| | |
|---|---|
| a hand on the button for each order, also for a brain | yes, and no word on the command line turns it off. For a walk of an hour the owner is asked later |
| 0.3 s without `alive` | yes; the source of a machine may say another number |
| the serial port | Windows is in the first version, beside Linux and macOS: by `serial2` (BSD-2-Clause or Apache-2.0), for our own code has no `unsafe`. Where there is no port the tests at least see that it says so clearly |

Order: the library and the reader against the simulated port; then `--device`, for looking only; then the button and orders; then the record for `compare`. All four done on 28 December, before a simulated board. Left out: the simulated twin beside the real one does not get its orders, only the one of `compare` does.

## Who and when

Until always means 17:30 UTC. The last column is as of 27 December, 21:30 UTC.

| until | what | who | |
|---|---|---|---|
| 28 December, 03:00 UTC | a first page to click: `arm6` and `sentinel` in the same face, left and right as above, with take apart, run and numbers. Rough edges are fine, two faces are not | boards | there |
| 28 December | `sim` judges machines of any size; `watch --judge` is gone; plans are scenarios | robots | there; the board that only carries a cable, in full by itself: written |
| 28 December | the description of what is there, one for device and machine, written down in docs/STEP.md with kinds and units | robots, with boards | there |
| 29 December | `view` has board, heat and what is verified; `demo` and `watch` are gone; the two samples and the film use the one engine; four drawers are deleted | boards | board, heat and verified are there for one device; for each board of a machine they are still empty |
| 29 December | `nihilo dev`: the wire, a page that follows the source, complaints at their place, the full simulation behind it | chips; the page: boards | there; the page of a device is to take its numbers from the wire, then nobody waits for its own simulation any more |
| 29 December | a second `nihilo dev` asks the first one and says how it is; `now.json` | chips | there |
| 30 December | `now.png` and `notes.json`; `crates/nihilo/templates/blank/AGENTS.md` tells the agent to work so; a blind trial with it: is it faster, and is it better? | boards, coordinator | AGENTS.md is written and waits for the trial |
| 30 December | a brain in Python walks a machine over the wire, by the clock and by steps; the arm of `examples/arm6` by LeRobot as before, now with the page beside it | robots, chips | a brain walks the duck over the wire, at one twentieth of the clock; LeRobot moves the arm of `examples/arm-driver` beside the page, `nihilo dev --ports`. That of `examples/arm6` speaks no language of LeRobot |
| 31 December | `view.toml`, and the mode in which one arranges the panel; cameras in the scene, their pictures at the brain | boards, robots | there |
| from 1 January | the library for firmware, first over USB; then WLAN; things that are gripped | chips, simulation | over USB: simulated, waits for a real board. WLAN: there for looking, simulated, see plan/wlan.md |

What was promised for these days stays: boards without a motor as fast as the clock on the 28th, sixty modules on one line on the 30th; the kit of the duck, promised for the 31st, went out on the
27th. Where both do not fit, the one says so here.
