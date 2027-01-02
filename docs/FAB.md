# From layout to factory

What `nihilo fab` writes and the rules it follows. Limits and prices are those of JLCPCB, which makes and assembles single prototypes and
publishes both; other factories read the same files. The facts are of 23 to 25 December 2026, from the pages at the end; where the factory
contradicts itself, the stricter statement counts.

## The package

```
build/fab/
  order.md              what to upload, what to choose, what to look at before paying
  manifest.json         every file with size and SHA-256, and the state of the source
  electronics/          <name>-gerber.zip, the same files unpacked in gerber/,
                        <name>-bom.csv, <name>-cpl.csv, purchase.csv,
                        <name>.kicad_pcb and .kicad_pro, and .kicad_dru
                        where a net has more than 30 V
  mechanics/            base, lid, one plunger per button: .step and .stl;
                        solids/ has the brackets, links and housings of the source
  firmware/             <name>.bin and .elf, exactly what was simulated
  report/               results of check, sim, redteam, heat, copper, cost;
                        view.html shows all of it to the person who decides
  test/                 test plan, script for the operator, jig: .step and .stl, jig.md
```

An error at any stage, a scenario that fails, an attack that is not tolerated: no package. An attack on what no scenario looks at counts as
`not judged` and stops none (R022). The board is written as soon as it has passed. `test/` takes longest and comes last; until then the
report, the page, `manifest.json` and `nihilo deploy` say what is lacking. With it `order.md`, "When the boards arrive", names the three
largest groups of mistakes that the test does not find, and the parts to look at; and the places of the parts whose names found no room on the board.

## A board that stays

`nihilo fab` writes a board that passed into `nihilo.board` beside the source, and what is poured on it into `nihilo.copper`. From then on
that is the board: no newer Nihilo and no empty cache moves anything on it, so the next ten are the ten you have. Commit both files. What
you change in the source decides what becomes of it:

| You change | The board |
|---|---|
| a value, a price, the firmware, a scenario | stays, and the rules judge it again |
| a text on it | stays, and its texts are printed anew |
| a part more or one with another name in the source, a connection more, pads that lie elsewhere | no longer fits: it is laid out anew, and `F037` says why |
| anything else, as its size or a part less | stays if the rules find nothing wrong, and is laid out anew otherwise |
| a current so much larger that a track gets too warm | the same |
| nothing, and a newer Nihilo finds a fault in it | stays, and `F037` says so: you may have ordered it |

What to do then:

    F036  nihilo.board cannot be read   git checkout nihilo.board     or delete it, and the board is laid out anew
    F037  it was laid out anew          nihilo fab                    keeps the new board once it passes; to keep the old one, undo the change
    F037  its copper was poured anew    git checkout nihilo.copper    if boards are made already; otherwise nihilo fab writes it again

To have another board although this one fits, delete `nihilo.board`, or try with `--effort 4` or `--seed 2`: what you ask for so is laid out
without a look at the file, and takes its place once it passes.

## Board files

Coordinates in all files are those of the layout: millimetres, lower-left corner of the board at (0, 0), y up, bottom layers not mirrored.

**Gerber.** RS-274X, format 4.6, metric. All files are always written, empty ones too.

- `.GTL` `.GBL`: copper outside, `Copper,L1,Top` `Copper,Ln,Bot`, positive
- `.G1` `.G2` ..: copper inside, from the component side down, `Copper,L2,Inr` `Copper,L3,Inr` .., positive
- `.GTS` `.GBS`: openings in the solder mask, `Soldermask,Top` `Soldermask,Bot`, negative
- `.GTO` `.GBO`: silkscreen, `Legend,Top` `Legend,Bot`, positive
- `.GTP` `.GBP`: solder paste, `Paste,Top` `Paste,Bot`, positive
- `.GKO`: outline, `Profile,NP`, without polarity

These are `TF.FileFunction`, which wins over the file name; the names give the order of the layers inside. Attributes are comments, `G04 #@!
TF.FileFunction,...*`. Copper says what each piece is, a pad also its part, pin and net.

The outline layer holds one closed contour, 0.15 mm wide, whose centre is the edge, with arcs. Pieces cut out of the board are further
closed contours in it and in no drill file: milled, at least 1 mm wide, corners of 0.5 mm or more. Everything keeps away from them as from
the edge.

**Drill.** Excellon 2, `METRIC`, with decimal point, absolute, diameters of the finished hole. `<name>-PTH.drl` has vias, plated holes and
plated slots, `<name>-NPTH.drl` everything unplated. Every hole goes through all layers. A slot is `X..Y..G85X..Y..` between the centres of
its round ends, with the width as tool. Vias and leads have tools of their own.

**What goes where.** Mask openings are the pads grown by `mask-margin` and unplated holes grown by 0.1 mm; vias stay covered. Paste is
printed on the pads that ask for it; the factory adapts the openings to its stencils. Silkscreen has strokes and pin-1 dots of the
footprints, designators and texts, cut back to 0.15 mm from every mask opening and from the outline. A pin-1 dot is never cut: the factory
believes it more than the placement list. It moves up to 0.8 mm to stay 0.1 mm (an estimate) off the hole of a via; where it cannot,
`order.md` names the part.

**Archive.** `<name>-gerber.zip` holds the Gerber and the two drill files, nothing else. Anything in the name of the device but letters,
digits, `-`, `_` and `.` becomes one `-`.

## Assembly files

All are CSV after RFC 4180, UTF-8 without a mark at the beginning, lines ending with CR LF.

`<name>-bom.csv`: one line per part number, or one for every 200 designators. The comment is the value in ASCII (`470R`, `1k`, `100nF`), or
the maker's number. A land pattern whose name is only a size gets the letter of its class.

```
Comment,Designator,Footprint,JLCPCB Part #
100nF,"C1,C2,C5",C0603,C14663
```

`<name>-cpl.csv`: one line per part, both sides in one file.

```
Designator,Mid X,Mid Y,Layer,Rotation
C1,12.4000,8.1000,T,90
```

The factory places what is in both files, parts with leads included. In neither are parts fitted by hand and their accessories, parts
without an LCSC number, parts of which nobody has said how the factory draws them, and test points.

`purchase.csv`: everything to buy for the `quantity`, screws included, and with 0 pieces to buy what is `owned`: who fits it,
`assembler` or `you`, how many a device needs, how many to buy, price and day, maker, numbers, datasheet. What both fit is there twice.

**Angles.** The assembler lays its own drawing of the part number at the given place and angle. `cpl` in the package says how that drawing
lies on our pattern: its centre `(cx, cy)` and the angle `k` to add. With a part placed at angle `a`:

- `Mid X`, `Mid Y` = the point `(cx, cy)` of the footprint, on the board.
- `Rotation` = `a + k` on the component side, `k - a` on the solder side, modulo 360.

The angle belongs to the part number, not to the footprint: two converters in SOT-23-5 need 270 and 180. `cpl 270deg seen`: somebody has
compared it with the factory's preview. All others count as unseen, and `order.md` says so.

## Rules

`drc` measures these on the finished geometry, in millimetres. A distance is too small when more than 0.0005 mm are missing. `rules { .. }`
changes our value; no rule goes below the limit of the factory. Our value/the limit:

- copper to copper of another net: 0.2/0.1, between surface pads 0.15
- narrowest copper, pours included: 0.2/0.1
- via: hole 0.3/0.15, pad 0.6/0.25, ring 0.15/0.05
- copper to a hole of another net, plated or not: 0.2/0.2; copper inside to the hole of a pad: 0.3/0.3
- copper to board edge: 0.5/0.2
- wall to wall of two holes: 0.5/0.45 between pads, 0.5/0.2 between vias
- solder mask between two pads of different nets: at least 0.1, white and black 0.13; its opening to copper of another net: at least 0.09
- silkscreen: lines 0.15/0.15, height of letters 1.0/1.0, distance to pads 0.15/0.15

What a package may ask for, at least:

- surface pad: 0.2 wide, and as much copper as 0.25 x 0.25; round 0.25, for balls 0.2 with `finish enig`
- plated hole: 0.15, and a tenth of the thickness of the board; ring around it 0.18; plated slot 0.5 wide and twice as long
- unplated hole 0.5, unplated slot 1.0

The factory writes "minimum SMD pad 0.25 x 0.25" but assembles pins 0.35 apart: we read that as a size, not as a width; it has not said so.
Four and six layers it etches to 0.09; we do not use that.

With copper thicker than 35 um:

- track and gap: up to 70 um 0.16, up to 87.5 um 0.2, up to 122.5 um 0.25, up to 157.5 um 0.3
- ring around a plated hole 0.25; solder mask between pads 0.2 in any colour

Beyond that:

- **Every net is one piece.** Copper narrower than the narrowest track does not connect: the layers are shrunk by `track / 2 - 0.002` before
  the pieces are counted. Such a neck is a fault also where the net has another way.
- **No two nets touch.** Nets are read from the copper: a track that hangs only on pads of another net belongs to that net.
- **Keep-outs** of footprints hold for tracks, vias and pours of everybody, on the side of the part; one for all three holds inside of the
  board as well. Allowed are pads of the part itself and a track that ends on one, the shortest way from the rim. `keepout` around a screw
  holds for copper on every layer.
- **Unplated holes** stay 0.3 mm away from the edge of the board.
- **Vias stay covered.** Between the hole of a via and a surface pad of its own net there are 0.1 mm of solder mask, white or black 0.13, so
  that no solder runs into the hole. Only the pad below a chip, if it is ground or a supply, gets a grid of vias, about 1 mm apart, with
  holes of 0.3 mm at most (TI, SLOA122): a pad with more than twice the area of every other one between pins on two sides.
  If its net has nothing on the other side it gets an area there, up to 1.5 mm around the pad: ground keeps out, tracks of others may cut into it.
- **Parts** stand where the [placement rules](../crates/nihilo-geom/src/place.rs) let them, and every `place` of the source is kept. Without
  `bottom` a part stands on the component side. Bodies keep 0.3 mm of air, above and beside each other. A part whose footprint has an `edge`
  faces an edge of the board, wished or not, and ends at most 0.2 mm inside it.
- **`part-gap`** between pads and bodies of two parts is 0.5 mm, 0.15 mm at least. Not checked is what the factory wants beside larger
  parts: 0603 0.18 mm, SOT 0.2, SO 0.4, QFP 0.5, QFN and BGA 1.
- **Wishes** that cannot be kept even by the parts they are about are F001: no layout. One that is lost in the crowd is F021.
- **Texts** `at` a place are on the component side, those `near` a part or a pin on the side of that part; if the pin has a hole, on the
  component side.
- **Designators** give way first, those of parts with two contacts before larger ones, those of parts soldered by hand last of all but the
  texts of the source. `fab` names those that found no room, F021 those of parts soldered by hand. Letters never get smaller than
  `silk-text` and are never cut.
- **`power-track`** is what supply tracks get from 1 mm beyond a pad on. The computed voltage drop and temperature decide whether it
  suffices.

**Builds.** What boards of more than two layers are pressed from, in millimetres, with the relative permittivity. Copper outside is 35 or 70
um, inside 15.2 um. The first of each number of layers is made if nobody asks; the factory's [list](https://jlcpcb.com/impedance) calls the
same layers "No requirement". All are 1.6 mm thick; six layers get gold, no tin.

- `JLC04161H-7628`: prepreg 0.2104 (4.4), core 1.065 (4.6), prepreg 0.2104
- `JLC04161H-3313`: prepreg 0.0994 (4.1), core 1.265, prepreg 0.0994
- `JLC04161H-2116`: prepreg 0.1164 (4.16), core 1.265, prepreg 0.1164
- `JLC04161H-1080`: prepreg 0.0764 (3.91), core 1.265, prepreg 0.0764
- `JLC06161H-3313`: prepreg 0.0994, core 0.55, prepreg 0.1088 (4.16), core 0.55, prepreg 0.0994
- `JLC06161H-7628`: prepreg 0.2104, core 0.4, prepreg 0.2028, core 0.4, prepreg 0.2104

**Layers.** Two: tracks on both, ground fills both. Four: signals, ground without a track, supplies (signals only where that saves a long
way), signals. Six: signals, ground, signals, supplies, ground, signals.

**Pours.** Ground fills what is left on every layer that is not for supplies. There every supply with more than one pad has an area, those
with the fewest pads first: up to 2.5 mm from the copper of its net, and the last one gets the rest. A pour keeps `clearance`, or what the
voltage asks for, `hole-clearance` and `edge`. Only what is wider than `track` + 0.02 mm remains: the free area shrunk by half of that,
pieces without a pad or via of the net dropped, grown again and cut with the free area. Surface pads and vias are joined solidly. Pads with
a hole get four spokes, `power-track` wide, across a gap of `clearance`; along the middle of the gap the area
may cover six times `power-track`. A spoke that would leave less than 0.12 mm beside a track is left out; a via of the net so close to such
a pad gets one of its own.

**High currents.** A net whose `amps` ask for more than `track` is laid like a supply. One whose `amps`, stated or found in the scenarios,
need more than one supply track gets areas on the layers outside; an area in the layer for supplies needs a voltage.

- Before anything is routed, room is set aside along the ways between its contacts that get least warm, a tenth wider than IPC-2221 asks for
  10 K, up to 10 mm, on both sides where one is too narrow, with as many vias as the current needs. Contacts are parts with at least 1.5 mm2
  of pads on the net, and those whose package says that they pass more than a supply track (`max` of the pins, `amps` in `rating`).
- Tracks of the net that only close a ring with its areas are taken away. Its pads with a hole are joined solidly.
- Where the current changes the side at the tab of a transistor, vias with holes of up to 0.3 mm go into the tab, as TI does it (SLVA959B);
  Wolfspeed advises against it for D2PAK.
- Holes of one part, and contacts of one connector, into which the source plugs different things (`cell.PLUS -- holes.A`, `load.P -- holes.B`) are
  places of their own: if the net gets too warm between them, room is set aside there as well. A hole in which only a resistor beside the board
  hangs, such as a leg of a thermistor, is held to what that lets through.
- Ground that states no `amps` is held to what the scenarios bring into it part by part, or to what the source states of the nets beside it,
  whichever is more: a part passes on what its largest net states and its pins bear, to each plug and all of them at once. The table of
  supplies in `report.md` says it if that is the source's. Its room is set aside only where it would get too warm in what is left.
- What a part passes on into ground, such as a shunt, gets as many ground vias within 3 mm of its pads as that current needs. They are added when the
  board is laid out, where there is room, and so are those that `vias 4 near r1.2` asks for.
- The computed temperature decides (P003), with all of `amps` going from each contact to every other, as far as they are made for it. Above
  25 K the same places are routed again, at most five times four attempts, with more room for hot nets; if that does not help, the parts get
  other places.

**Pins that measure** (`sense`) are nets of their own while tracks are laid: each ends in a short track that leaves the pad named after
`at`, if there is room on the side of the other pads of that part. All other copper of the net keeps its distance from it.

**Tracks** end in the middle of pads. None runs between two surface pads of a part that are closer than `track` + 2 x `clearance`.

## Enclosure

Base, lid, and one plunger per button, printed. Heights count from the component side of the board. M001 refuses what cannot be made and
says what to change.

- **Split.** The wall of the base ends at the surface of the board. Openings for plugs are notches in base and lid: sockets may stand out
  over the edge, and the board drops in from above. Both print without support, the base on its floor, the lid on its top.
- **Screws** come from below, through floor, standoff and board, into posts of the lid: at least two (C036), all of one thread. Pilot holes
  are 0.84 of the thread. Heads are flat and round (ISO 7380 and the like: M2 3.5 x 1.3 mm, M2.5 4.7 x 1.5, M3 5.7 x 1.65), sunk into the
  floor, 0.8 mm between their holes. The length is the shortest usual one with two diameters of thread in the lid; where none fits the heads
  sit deeper, or one diameter has to do. Standoffs and posts stay 0.2 mm inside `keepout`.
- **`ears`** lie level with the floor, 3 mm thick or as thick as it. The hole is its own width and 0.5 mm away from the wall, with 3 mm of
  plastic around it. `limits` counts them.
- **`text`** is cut 0.4 mm deep with strokes of 0.8 mm: a capital letter is at least 4.8 mm high. `beside`
  takes the closest place within 12 mm that is closer to its own part than to any other.
- **`feet`** have seats 0.4 mm deep and 0.2 mm wider than they are, alike in all corners where screws and openings allow it.
- **`stands`**: a plate 3 mm thick and two walls of 2.4 mm, 0.2 mm of air around the case. The slot is 8 mm deep, or down to 5 mm where
  openings of the case would take more than half of a wall; the walls leave openings and words free, 1 mm around them. How far the plate
  reaches follows from 15 degrees of tilt with the weight in the middle of the case (an estimate: a battery on one side is not seen, nor
  the push of a finger or the pull of a cable). It is printed on its wide face.
- **`magnet`**: behind a skin of 0.8 mm, in a seat 0.2 mm wider and 0.1 mm deeper than it is, with a wall of 0.8 mm.
- **`door`**: a plate as thick as the wall with 0.2 mm of air around and a tab at both ends of the longer side. A screw pulls each tab
  against a boss and cuts its thread into the plastic.
- **Openings** follow the parts; what is on the solder side looks out through the floor. Plugs go through the side wall, in openings as
  large as the package says, grip of the cable included: those of two sockets must not overlap. Windows less than 0.8 mm apart become one.
  Light holes, air slots (1.2 mm wide, 1.2 mm apart) and sound holes (1.2 mm, every 2.2 mm) make way for walls, screws and windows down to
  half of their area.
- **Buttons.** Where the actuator is more than 1 mm below the outer face of the lid there is a plunger: a shaft 0.4 mm thinner than the
  hole, from 0.2 mm above the actuator to 1 mm above the lid, with a collar 0.1 mm under the lid or in a pocket of it. In the floor it ends
  flush.
- **Shafts** of encoders and potentiometers come out through a round hole. The knob that goes onto one is not in the list of parts: `order.md` says so.
- Nothing is thinner than 0.8 mm, nothing overhangs by more than 45 degrees except bridges of up to 10 mm.

STEP files are exact solids in millimetres, STL files the same shape within 0.01 mm, in the coordinates of the board.

### Production test

What the test measures by itself needs no word in the source: resistance and capacitance of every contact, the diodes in the chips behind
it, neighbours against each other, buttons held down, voltages, currents, and whether the big parts are there. What it asks of the firmware
and of a person comes only from these words of the scenarios:

- `expect term "..."` before anything is done: the board has to say it after its start.
- `at .. send term "..."`: the jig types it, to the terminal that the scenarios have most to do with; a `SerialNode` or a `PairNode`
  (RS-485) of `world/serial-node` counts as one. If the board says nothing by itself, the jig waits as long as the scenario before the first
  line.
- `at .. send hub "123#01\n"`, `expect hub "181#02"` with a `CanNode` of `world/can-node`: the jig is a node of the bus, through a USB adapter
  for CAN that `test/jig.md` names. Its resistor of 120 ohm is on only if the board has none between the two wires. Frames less than 0.2 s apart go out in one step and in the beat of the scenario, so that a device that
  stops when its hub falls silent does not stop; any answer after the first of them counts. `alone` and `error` give no step.
- `at .. press sw`, `set sw.pressed`: the operator does it.
- `set` of a temperature above 35 °C, of a humidity above the usual: hot air, or a breath, on that sensor. `set` of a stimulus whose package
  says `hand "Hold the magnet at {}." "..."`: the operator does that.
- `expect term "..."` between one act and the next: the jig waits for it one and a half times as long; of several lines only for those that
  have not come before.
- `expect` of current or light of a LED or a sounder, `frequency`, `lit` of a display: the operator says what is to be seen or heard.

`at 0s set` of a part of `harness`, `ambient` at 0 s and `expect volts` give no step. A `Wlan` or `Lan` of the scenarios is not at the jig: the board finds no network there. Anything else ends the scenario for the test, and what
comes after it is lost (`Q011`): give commands in scenarios that do nothing but `send` and `press`. Of several devices it takes one line
that the first passes to the second. A step stays only if all good boards pass it (`Q005`), if it finds a mistake that no other one finds,
and if there is time for it (`Q006`). Every button keeps one whatever that finds; `Q015` names those of which
nothing can be seen. A part that complains on good boards and not on the usual one is named (`Q013`). Mistakes that no
instrument shows, only a look at the solder, are counted apart.

- A resistance that climbs, because something behind a diode or a transistor fills, is read after the seconds that the step names.
- Every socket gets a plug: buy the ones that `test/jig.md` names and lead each contact out on a wire. Nets without a test point or a round
  hole get spots of bare copper, 1 mm wide, on the solder side where there is room, at the end of a track of up to 8 mm if nothing is free nearer; `test-points none` in `board` does without.
  `test-points top` puts them, and the test points that are added, on the component side, for a board whose solder side lies against cells or a wall: the
  contacts then stand in the clamp, between the parts. A net without room there is touched from below at a lead, if it has one (`Q009`). `Q014` tells
  of a net out of reach worth a contact.
- The jig types a line right after the answer to the last: a slow device answers when it is ready.
- The jig talks through a serial adapter at two contacts. If the scenarios talk to a `Computer` that opens the USB serial port of the board,
  and to no `Terminal`, a cable stays in its socket. **Cut the 5 V wire of that cable**: the jig feeds the board and must see all of its
  current. Of that socket the other row of contacts and those that carry no data stay untested.
- `test.py` takes the port that was not there before the board had power, or the one under `port` in station.json.
- If the firmware reports what a sensor measures, `test.py` asks once what a thermometer or hygrometer beside the jig shows, and compares
  every board with that. Without an instrument press Enter: a sensor 10 K off then passes, and the results say `not compared`.

### Jig

Five printed parts hold the finished board on the contacts, without screws: `jig-foot`, a frame for the wires; `jig-bed`, in which the board
lies on pins through its screw holes; `jig-clamp`, which presses it down; `jig-key-1` and `jig-key-2`, bars that hold the clamp.
`test/jig.md` tells how to print, assemble, wire and use it, what to buy, and what is left of the test with a multimeter and nothing else.

- **Contacts** are P75 in receptacles R75, pressed in until they are flush with the rings around them: 2.6 mm below what the contact
  touches, 3 mm beside something high. Two on the same side need 2.4 mm from middle to middle.
- The board goes in one way only. Sockets, displays, lights and buttons stay open.
- A contact with which no jig can be made is left out for another pad of its net, or its net stays untouched (Q008); never ground, the
  supplies, and the lines of tools and terminal.
- Where no jig can be made (M002) the package is written without one, and `test/jig.md` tells how to hold the contacts by hand and what to
  change for a jig.

## What nets ask of their copper

`net .. amps .. volts ..` and `pair` lead to these numbers, which stand in `report.md`.

- **Width by current**: 10 K warmer than the board by IPC-2221, amperes = k x kelvin^0.44 x (square mils)^0.725 with k = 0.048 outside and
  0.024 inside. 1 A needs 0.30 mm of 35 um copper outside.
- **Vias by current** (TI, SLVA959B): 0.55 A for a hole of 8 mil, 0.81 for 10, 0.84 for 12, 1.1 for 16 and more.
- **Distance by voltage**: up to 30 V nothing beyond `clearance`, then table 6-1 of IPC-2221 as
  [pcb-toolkit](https://docs.rs/crate/pcb-toolkit/latest/source/src/spacing.rs) has it, inside/under the mask/between bare pads: up to 100 V
  0.1/0.3/0.64 mm, 150 V 0.2/0.8/0.8, 300 V 0.2/0.8/1.25, 500 V 0.25/1.6/2.5. Placer, router and areas keep them, by the voltage and the
  `volts` of a net, and by more if a scenario has shown it. F010 and KiCad's rules hold the board to the source, P011 to the scenarios. Pins
  of one part are as close as their maker made them: within 0.25 mm of its own pad a track needs only `clearance` to the pins beside it.

  The factory's [guide](https://jlcpcb.com/blog/pcb-voltage-clearance-guide) asks for less, at 51 to 100 V 0.15 mm between bare copper and
  0.10 under the mask, and names IPC-2221B as well. We keep the larger numbers.

  All this is against sparks and leakage, not the insulation that protects people from mains voltage: no device here has any.
- **Filled again in KiCad**, areas can get necks that its check calls `connection_width`. The areas in our files have none.
- **Pairs**: the potential is solved in the cross section of each layer, with an unbroken plane on the next layer, inside on both, ground
  beside the pair as far away as `clearance`, and solder mask of 0.02 mm with a permittivity of 3.8. The factory's list has 3.8, too, and
  0.015 mm on copper, 0.030 beside it. Two tracks as close as `clearance` get the width that gives the ohms; if `track` is too wide for
  that, they move apart. That is within 1 % of the published formulas of Cohn, Hammerstad and Jensen, for four and six layers within 2 % of
  the field solver `atlc`. Pairs are laid first, only next to an unbroken plane of ground, with detours where one
  would become longer. Up to 3 mm in another form, for vias or a detour, and 3 mm for each pad count as part of the pair.

  The factory's free test of the impedance allows [20 %](https://jlcpcb.com/help/article/multi-layer-pcb-standard-laminated-structures), a
  closer one costs extra; its table of capabilities says 10 %. No width was held against the factory's own calculator.

## Cost

`cost` adds what one device takes at the quantity asked for: parts, smallest orders included; bare boards; assembly; printed plastic;
screws. Not in it: shipping, customs, taxes, spare parts for the feeders, the test jig, the work of putting it together. Every item says how
it came about and of which day the number is; parts without a price are named. In US dollars:

**Assembly**, for the whole order, with the services Economic and Standard:

- setup and stencil: Economic 8.18 + 1.53, one side only; Standard 25.56 + 8.21 for each side
- per part number: Economic 0 for class Basic, 3.07 for Extended; Standard 1.53. "Preferred Extended" counts as Extended, parts with leads
  only as nothing
- surface joint: 0.0016; Standard 0.0013 from 50,001 on, 0.0012 from 100,001 on, and at least 0.48 per board
- joint by hand, leads in plated holes and the shell tabs of a USB socket too: 3.58 once and 0.0164, from 10,001 on 0.015, from 30,001 on
  0.012
- packing 0.50 with Standard; Confirm Parts Placement 0.45; a board larger than 650 cm2 57.46

Economic takes parts on one side, none marked `standard-only`, boards from 10 x 10 to 470 x 500 mm, and of these:

- 0.8 mm: green with tin, 2 to 30 pieces; 1.0 and 1.2 mm: the same, also black
- 1.6 mm: green with any finish and black with tin 2 to 50; blue and purple with tin 5 to 30; red and white with leaded tin 5 to 30
- four layers, usual build, green: 2 to 30 of 1.0 mm and 2 to 50 of 1.2 mm with tin, 2 to 50 of 1.6 mm with any finish
- six layers, usual build, green: 2 to 30 of 1.6 mm with gold. The table does not say which rows are for how many layers: we go by their order

The table has no column for copper, and no other public page says whether Economic takes other than 1 oz (read on 2 January 2027). Such a board
stays with Economic; `order.md` says that the page may refuse it, and what Standard costs more.

Where both services can be chosen for an order Standard costs at least 14.93 more, and what is missing to that is taken as a handling fee (the
factory's page of prices, read on 2 January 2027). So Economic is always the cheaper one where it can be had, however many parts are Extended. The
bill of `fab` has no such fee: it takes Standard only where the rules above leave no choice, and there the text of the page names none, though
its table has "≥ $14.93" in the column of Standard without a condition. Who chooses Standard where Economic
can be had pays what is missing.

Everything else is Standard, up to 460 x 500 mm, which adds rails of 5 mm on two sides and brings boards to at least 70 x 70 mm. Neither
puts parts on a single board.

**Bare boards**, two layers, 1.6 mm, green, quoted for 100 x 100 mm:

- 5 pieces, the fewest: 2.00 (offer), finish tin without lead 1.30 or gold 17.70; 10 pieces: 5.00 (offer), 1.60 or 18.90
- 30 pieces: engineering 4.00, area 28.90, tin 2.50 or gold 23.50; 100 pieces: 8.00, 74.60, film 2.80, 10.00 or 39.70

The offers hold up to 100 x 100 mm. Beyond them area and film go by the area, within 0.10 of two quotes; between 30 and 100 pieces the rates
are interpolated, further on they stay. The finish of smaller boards counts as for 100 x 100 mm. For other colours and thicknesses no price
is known, nor for thick copper: what the factory publishes says that 70 um cost more, not how much (looked at on 2026-12-28). Nor for small vias: a hole of 0.15 mm always costs extra, one of 0.2 or 0.25 mm if its pad is smaller than 0.45 mm.

**Four and six layers**: nobody has asked for a quote. Published are, for 5 pieces up to 100 x 100 mm, "from" 7 and "from" 35; for 100
pieces with four layers 106.30 (March 2024), with six 670 to 950 for 100 x 80 mm (a competitor about the factory). Everything else is an
estimate in proportion to two layers, for six from the middle of that range, and the item says so.

**Plastic** counts as solid, material only: PLA 1.24 g/cm3 at 19.99 a kilogram, PETG 1.27 at 20.99, ABS 1.04 at 19.99, ASA 1.07 at 29.99. So
does every `solid` printed in one of these; the report names the others, TPU among them. **Screws** cost 0.0069 from 50, the smallest order, 0.0064 from
500, 0.0054 from 10,000.

**A machine of several boards** is an order for each kind of board, and each costs what it costs alone. Only parts and screws that a person
buys are bought once for all boards. A device that is nothing but bought parts, such as a camera on the cable of a computer, needs
neither a scenario nor a package: `purchase.csv` lists it, with the date of its price or without a price, and `order.md` says "bought,
nothing to make". That holds only while no pin of it has a net, no cable of the machine leads to it, nothing of it is on a board, drawn or
programmed, and its source states no limits, board, safety or scenario. With any of these it is judged like all others.

## Ordering

`nihilo deploy` prepares the order; a person places it. `order.md` says which file goes where, what to choose in every field, what to
compare in the viewer, the list of parts and the preview of the placement, what it will cost, what to buy and solder oneself. It lists the
parts with a direction by how sure their angle is and ends with what nobody has verified. Copy its remarks into the order: "Solder mask
bridge is required." when any web is narrower than 0.2 mm, for Standard the two edges that may carry the rails, and what parts do not bear by the
`handling` of their packages: the side that has to go through the oven last, no washing, a cover that stays on.

A table of its own has what no factory of boards makes, without a price: the printed case, each `solid`, the screws of an `assembly`.

## Known gaps of these facts

- Plated slots: the capability table allows 0.5 mm, two articles say 0.65. The shell slots of our USB socket are 0.6 mm wide.
- Holes without copper: the table wants them in the outline, the factory's guide for KiCad in a drill file of their own, as here. Slots
  without copper "will be missed" there, says a third page; `order.md` warns of it.
- No page gives a distance from an ordinary hole to the edge of the board, or says from which corner the placement list counts: we count
  from the origin of the Gerber files.
- Parts to edge: 0.3 to 2.5 mm, depending on the page. Holders for boards with sockets over the edge cost 16.42 (below 30 boards), 24.63
  (below 100) or 41.04; no page says whether our USB socket needs one.
- X-ray pictures of hidden joints: 1.64 apiece up to 10, 0.82 up to 50, 0.49 up to 200, 0.33 beyond.
- What it costs to dry parts such as the WS2812B is not public.
- No quote has ever been made for an assembled board of ours.

## Sources

JLCPCB: [capabilities](https://jlcpcb.com/capabilities/pcb-capabilities),
[assembly capabilities](https://jlcpcb.com/capabilities/pcb-assembly-capabilities),
[assembly prices](https://jlcpcb.com/help/article/pcb-assembly-price),
[joints](https://jlcpcb.com/blog/reduce-pcb-assembly-cost-prototype),
[ordering assembly](https://jlcpcb.com/help/article/how-do-i-place-a-pcba-order),
[rails](https://jlcpcb.com/help/article/how-to-add-edge-rails-fiducials-for-pcb-assembly-order),
[tooling holes](https://jlcpcb.com/help/article/how-to-add-tooling-holes-for-pcb-assembly-order),
[ordering](https://jlcpcb.com/help/article/instructions-for-ordering),
[Gerber files](https://jlcpcb.com/help/article/gerber-files-preparation),
[files from KiCad](https://jlcpcb.com/help/article/how-to-generate-gerber-and-drill-files-in-kicad-9),
[BOM and CPL](https://jlcpcb.com/help/article/advice-for-bom-and-cpl-files-preparation),
[room for parts](https://jlcpcb.com/help/article/minimum-spacing-for-smd-components),
[terms of assembly](https://jlcpcb.com/help/article/terms-and-conditions-of-jlcpcb-assembly-service),
[quote page](https://cart.jlcpcb.com/quote).
Ucamco: [Gerber format 2026.05](https://www.ucamco.com/files/downloads/file_en/554/gerber-layer-format-specification-revision-2026-05_en.pdf),
[XNC drill format 2021.11](https://www.ucamco.com/files/downloads/file_en/452/xnc-format-specification-revision-2021-11_en.pdf).
Placement angles: from EasyEDA's drawings of the part numbers, unconfirmed; those marked `seen` were compared with previews published by [kicad-jlcpcb-tools](https://github.com/Bouni/kicad-jlcpcb-tools). EasyEDA's terms do not allow programs to read its library: a person takes the angle of a new part from the assembler's preview.
Filament: [MH Build Series](https://www.matterhackers.com/store/c/1kg-filament-spools).
Screws: LCSC C39675880.
