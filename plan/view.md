# One page for people, one command

What the owner wants, 27 December: the words had become too many. Whether something is right is what `nihilo sim` says, and there is no second word for it. What people look at is
one command that writes one page with one face for everything, whether it is a small device or a whole robot: the picture in three dimensions on the left, what one can do on the
right. Taken apart, the board, the heat, a run, the numbers, touching it: all in there and kept up in one place. Scene and panel can be made one's own. And it has to be thought of
now that a brain on Linux, cameras in the scene and real devices will be joined to it, by WebSocket and later by WLAN.

## Two words instead of five

| | today | from now on |
|---|---|---|
| the agent asks whether it is right | `sim`, `watch --judge` | `nihilo sim` |
| a person looks at it and touches it | `view`, `demo`, `watch`, and the film of `sim --frames` | `nihilo view` |

- **`nihilo sim` judges machines of any size.** `nihilo sim squat` plays a machine in full if that is a matter of minutes. If not, it plays the whole with joints of a few numbers and then,
  in full, the hardest seconds of the joints that were pressed hardest, and gives one answer: passed or not, which joints were judged in full, and why the others need not be. `--whole`
  plays everything in full, however long that takes. The plans of `watch.toml` become scenarios as all others are.
- **`nihilo view` writes `build/view.html`.** One file, no network, nothing to install. `nihilo view --live` serves the same page and joins it to whatever runs: the full simulation, a brain, a
  device on the table.
- `demo` and `watch` go. Whoever still types them is told the new word. What they can do is not lost: it moves into the page. `small` stays for whoever builds Nihilo; `view` makes the
  small form by itself.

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

There are five drawers today, each written for one page: `crates/nihilo/view/stage.js`, `crates/nihilo/demo/stage.js`, `crates/nihilo-motion/page/film.js`, and those of the two samples below
[page](page/README.md), some 5000 lines. They become one. It is our own, WebGL2 without a library, because everything it needs has been written and tried by now, it adds about a
hundred kilobytes to a page that has to work without a network, and no program of others is needed at run time (CLAUDE.md). A sixth one is not begun: the others move into that of `view`.

| from | what |
|---|---|
| `view`, the ground on which the rest stands | shadows worked out anew for each picture, and softer while nothing moves; the board with its thousands of details, choosing with a click, exploded view, cut, heat, curves |
| `film.js`, `watch` | many bodies that move, going along with a machine, a hand that pulls, the engine in a worker |
| `demo` | materials, displays that shine, sound, buttons and plugs. Its light stays behind: it looks at a scene that stands still some hundred times, and would have to begin anew with every step of a robot |

It has to hold: 60 pictures a second for a body of 32 joints with its boards on a laptop without a graphics card of its own, 30 on a phone of three years ago, first picture within two
seconds, a page below 10 MB. Measured with a slowed processor in the test, and on a real phone as soon as somebody holds one against it.

The bodies are moved by `rt/nh_bodies.c`, ours as well, in the page as in the simulation. What it lacks for scenes, whole shapes that touch and a cup that is gripped, comes there and is held against
MuJoCo.

## The wire

`nihilo view --live` opens one WebSocket. Pages, brains and devices all speak the same messages, those of `nihilo step`: what is there, what to do, what was heard. So a brain that walks
the simulated robot walks the real one without a line changed.

    page (person) ──┐
    brain (Linux) ──┼── nihilo view --live ──┬── the full simulation
    another page  ──┘                        ├── the quick one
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

## Who and when

Until always means 17:30 UTC.

| until | what | who |
|---|---|---|
| 28 December, 03:00 UTC | a first page to click: `arm6` and `sentinel` in the same face, left and right as above, with take apart, run and numbers. Rough edges are fine, two faces are not | boards |
| 28 December | `sim` judges machines of any size; `watch --judge` is gone; plans are scenarios | robots |
| 28 December | the description of what is there, one for device and machine, written down in docs/STEP.md with kinds and units | robots, with boards |
| 29 December | `view` has board, heat and what is verified; `demo` and `watch` are gone; the two samples and the film use the one engine; four drawers are deleted | boards |
| 29 December | `view --live`: the wire, with the full simulation behind it | chips |
| 30 December | a brain in Python walks a machine over the wire, by the clock and by steps; the arm of `examples/arm6` by LeRobot as before, now with the page beside it | robots, chips |
| 31 December | `view.toml`, and the mode in which one arranges the panel; cameras in the scene, their pictures at the brain | boards, robots |
| from 1 January | the library for firmware, first over USB; then WLAN; things that are gripped | chips, simulation |

What was promised for these days stays: boards without a motor as fast as the clock on the 28th, sixty modules on one line on the 30th, the kit of the duck on the 31st. Where both do not fit, the
one says so here.
