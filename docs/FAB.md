# From layout to factory

What `nihilo fab` writes and the rules it follows. The factory everything is
measured against is JLCPCB, because it makes and assembles single prototypes and
publishes its limits and prices. Nothing in the source language refers to it, and
Gerber, drill, BOM and placement files are read by any other factory as well.

All facts below were looked up on 2026-12-23; the pages are listed at the end. Where
the factory contradicts itself, the stricter statement is used.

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

An error at any stage, a scenario that fails, an attack that is not tolerated: no package.
It is written as soon as the board has passed all of this. What is in `test/` and the share of mistakes that
the test finds take longest, and the board does not depend on them: they are added when they are done, and
until then the report, the page, `manifest.json` and `nihilo deploy` say what is lacking.
With the test comes, at the end of `order.md`, what it does not find: the three largest groups of possible
mistakes and the parts to look at.

## Board files

Coordinates are those of the layout: millimetres, lower-left corner of the board at
(0, 0), y up, the same in all files, bottom layers not mirrored.

**Gerber.** RS-274X, format 4.6, metric. A board of two layers has nine files, and
all of them are always written. A bottom
mask left out because nothing sits there would come back as a board covered with
mask, test points included. An image with nothing on it still defines one aperture:
gerbv takes a file without any for a broken one.

| file | content | `TF.FileFunction` | polarity |
|---|---|---|---|
| `.GTL` `.GBL` | copper outside | `Copper,L1,Top` `Copper,Ln,Bot` | Positive |
| `.G1` `.G2` .. | copper inside, from the component side down | `Copper,L2,Inr` `Copper,L3,Inr` .. | Positive |
| `.GTS` `.GBS` | openings in the solder mask | `Soldermask,Top` `Soldermask,Bot` | Negative |
| `.GTO` `.GBO` | silkscreen | `Legend,Top` `Legend,Bot` | Positive |
| `.GTP` `.GBP` | solder paste | `Paste,Top` `Paste,Bot` | Positive |
| `.GKO` | outline | `Profile,NP` | - |

The factory reads the order of the layers inside from these names. The attribute wins over
the file name, so it has to be right. Attributes are written as
comments, `G04 #@! TF.FileFunction,...*`, which by the standard (5.1.1) mean the same as
commands and which readers that do not know them pass over. Copper says what each piece
is, a pad also its part, pin and net; `.SameCoordinates` stands in every file. No file
says when it was made. The outline is one closed contour, 0.15 mm wide, whose centre is
the edge, with arcs where it is round. There is exactly one outline layer, and nothing else is on it. Pieces that are cut out
of the board are further closed contours in it, and neither drilled nor in a drill file.
Everything keeps away from them as from the edge. They are milled: at least 1 mm wide, corners
of 0.5 mm or more.

An area of copper is a region, dark, followed by its holes as regions, clear; larger
areas come first, because an area may lie in the hole of another. A contour that comes
closer to itself than 1 um is invalid (4.10.3, 4.14.2), so an area whose rim does so is
written as several contours that meet in that point. Tracks, vias and pads are drawn on
top of all areas, pads as one aperture each, turned ones too.

**Drill.** Excellon 2, `METRIC`, with decimal point, absolute, diameters of the
finished hole. `<name>-PTH.drl` has vias, plated holes and plated slots,
`<name>-NPTH.drl` everything unplated. Every hole goes through all layers. A slot is `X..Y..G85X..Y..` between the centres
of its two round ends, length minus width apart, with the width as tool. Vias and leads
have tools of their own even where the diameters are the same: the factory allows them
different tolerances.

**What goes where.**

- Mask openings are the pads grown by `mask-margin`, and unplated holes grown by
  0.1 mm. Vias stay covered.
- Paste is printed on the pads that ask for it. The factory adapts the openings to
  its own stencils.
- Silkscreen: the strokes and pin-1 dots of the footprints, reference designators
  and texts. Strokes are cut back to 0.15 mm from every mask opening and from the
  outline, lines are at least 0.15 mm wide and letters 1 mm high. A pin-1 dot must
  not be cut: when it contradicts the placement list, the factory believes the dot.

**Archive.** `<name>-gerber.zip` holds the Gerber and the two drill files and
nothing else. Names consist of letters, digits, `-`, `_` and `.`: anything else in the
name of the device becomes one `-`, and `board` if nothing is left
(`nihilo_fab::file_name`).

## Assembly files

`<name>-bom.csv`, one line per part number, or one for every 200 designators:

```
Comment,Designator,Footprint,JLCPCB Part #
100nF,"C1,C2,C5",C0603,C14663
```

The comment is the value, in ASCII (`470R`, `1k`, `100nF`), or else the maker's number.
A land pattern whose name is only a size gets the letter of its class, `C0603`.

`<name>-cpl.csv`, one line per part, both sides in one file:

```
Designator,Mid X,Mid Y,Layer,Rotation
C1,12.4000,8.1000,T,90
```

The factory places what is in both files, parts with leads included. Parts fitted by
hand, their accessories, parts without an LCSC number and parts of which nobody has said
how the factory draws them are in neither; test points are bare copper.

`purchase.csv` lists everything there is to buy for the quantity of the device, and with 0 pieces to buy what is `owned`: who fits
it, `assembler` or `you`, how many a device needs, how many have to be bought, the price
and its day, maker, numbers and data sheet. If both fit the same part, it is there twice,
because they do not buy together. The screws of the enclosure are in it, with their length.

All three are CSV after RFC 4180, in UTF-8 without a mark at the beginning; lines end with
carriage return and line feed, as those of the tools do that the factory recommends.

The assembler does not look at our land pattern. It puts its own drawing of the part
number at the given place and angle. How that drawing lies on our pattern is stated in
the package as `cpl`: its centre `(cx, cy)` and the angle `k` to add. With a part
placed at angle `a`:

- `Mid X`, `Mid Y` = the point `(cx, cy)` of the footprint, on the board.
- `Rotation` = `a + k` on the component side, `k - a` on the solder side, modulo 360.

`Placement::cpl` computes both. The angle belongs to the part number, not to the name
of the footprint: two voltage converters in SOT-23-5 need 270 and 180. Those in our
packages were found by laying the drawings of the factory's library over our pads.
Which of them somebody has also seen in the factory's preview is known for some numbers and
stands in the package, `cpl 270deg seen`; all others count as unseen, and `order.md` says so.

## Rules

`drc` measures these on the finished geometry. A distance is too small when more than
0.0005 mm are missing. `rules { .. }` in the source changes our value, but no rule may
go below the limit of the factory.

| | our default | factory's limit |
|---|---|---|
| copper to copper of another net | 0.2 | 0.1; 0.15 between surface pads |
| narrowest copper, pours included | 0.2 | 0.1 |
| via, hole and pad | 0.3 and 0.6 | 0.15 and 0.25 |
| ring around a plated hole | from the package | 0.18 |
| ring of a via | half of what `via` is wider than its hole | 0.05 |
| surface pad | from the package | 0.2 wide, and as much copper as 0.25 x 0.25; round 0.25, for balls 0.2 with `finish enig` |
| copper to a hole of another net, plated or not | 0.2 | 0.2 |
| copper inside to the hole of a pad of another net | 0.3 | 0.3 |
| copper to board edge | 0.5 | 0.2 |
| wall to wall of two holes | 0.5 | 0.45 between pads, 0.2 between vias |
| hole of a pad | from the package | 0.15 |
| any plated hole, against the thickness of the board | 0.3 to 1.6 | a tenth |
| plated slot | from the package | 0.5 wide, twice as long |
| unplated hole and unplated slot | from the package | 0.5 and 1.0 |
| solder mask between two pads of different nets | what the pads leave | 0.1; white and black 0.13 |
| opening of the solder mask to copper of another net | what `mask-margin` leaves | 0.09 |
| line and text height on the silkscreen | 0.15 and 1.0 | 0.15 and 1.0 |
| silkscreen to pad | 0.15 | 0.15 |

The factory etches boards of four and six layers a little finer, 0.09 and at 70 um 0.15. We
keep to the limits of two layers: below 3.5 mil it charges a fifth more, and another of its
pages wants 0.2 between tracks of 70 um on such boards.

It writes "minimum SMD pad 0.25 x 0.25" and says that it assembles pins 0.35 apart, with 0.15
between two pads. Both hold only if pads may be 0.2 wide, so we read the first as a size, not as
a width. It has not told us so.

The limits are those for copper of 35 um. Thicker copper is etched less finely:

| copper | track and gap | ring around a plated hole | solder mask between pads |
|---|---|---|---|
| up to 70 um | 0.16 | 0.25 | 0.2 in any colour |
| up to 87.5 um | 0.2 | 0.25 | 0.2 |
| up to 122.5 um | 0.25 | 0.25 | 0.2 |
| up to 157.5 um | 0.3 | 0.25 | 0.2 |

The factory writes 0.254 for the ring, ten thousandths of an inch. We take 0.25, as its
drills wander far more than the difference.

Beyond the tables:

- Every net is one piece. Copper narrower than the narrowest track does not connect:
  the layers are shrunk by `track / 2 - 0.002` before the pieces are counted. Such a neck
  is a fault by itself, also where the net has another way: the round end of a track has
  to lie in the pad. What stays in one piece is connected, also where only rims overlap.
  Beside a pinhole there is no neck, a hole in the copper that is nowhere wider than a
  track.
- No two nets touch. Nets are read from the copper, not from the layout's own claims:
  a track that hangs only on pads of another net belongs to that net.
- Keep-outs of the footprints hold for tracks, vias and pours of everybody; pads of
  the part itself, and a track that ends on such a pad, are allowed. The track has the
  shortest way from the pad to the rim of the keep-out, and 0.2 mm around that. A keep-out
  holds on the side of the part. One for everything, tracks and vias and pours, holds inside
  of the board as well: it is copper that the part minds. On the other side none holds.
- The room for the head of a screw, `BoardHole::keepout_mm` wide, is a keep-out for all
  copper on every layer.
- An unplated hole stays 0.3 mm away from the edge of the board: the outline is milled to
  0.2 mm and the hole drilled to 0.075 mm, and something has to be left between them.
- Vias stay covered: between the hole of a via and a surface pad of its own net there are
  0.1 mm of solder mask, white or black 0.13. Solder that runs into the hole is missing at
  the pad, and the factory does not answer for it. The pad below a chip is the exception: if it
  is ground or a supply it gets a grid of vias about 1 mm apart, with holes of 0.3 mm at most, as
  TI recommends for such packages (SLOA122). It is a pad with more than twice the area of every
  other one and pins on two opposite sides.
- Parts stand where [`nihilo_geom::place`](../crates/nihilo-geom/src/place.rs) lets
  them, and every placement wish of the source is kept. Without `bottom` a part stands
  on the component side. Bodies keep 0.3 mm of air, above and beside each other: that much
  larger than drawn some are made.
- Pads and bodies of two parts are `part-gap` of `rules` apart, 0.5 mm without a word. The least
  that a board may ask for is 0.15 mm, what the factory recommends between chips up to 0402. Its
  table wants more beside larger parts: 0.18 mm for 0603, 0.2 mm beside a SOT, 0.4 mm beside an SO,
  0.5 mm beside a QFP, 1 mm beside a QFN or BGA. That is not checked: many boards that were made
  have less.
- Between pads of two parts on nets that can have more than 30 V between them the placer keeps the
  distance of the table below, too. Tracks and areas only know `clearance`.
- A part whose footprint has an `edge` reaches through an edge of the board, wished or not:
  it faces the edge and ends at most 0.2 mm inside it, as exactly as outlines are milled.
- A wish that the board cannot keep even for the parts alone that it is about is F001: there is
  no layout. One that is only lost in the crowd is F021: the layout is made, and the finding says
  what it misses.
- Texts of the source are printed where it puts them: one that is `at` a place on the component
  side, one that is `near` a part or a pin on the side of that part. A pin with a hole has pads on
  both sides, and its name is on the component side. One that is `near` a pin is closer to a pad
  of this pin than to any other pad of the part.
- A part that is soldered by hand has its designator printed on its side. Where there is no room
  for it, `drc` says so as a note, F021.
- Letters give way in this order: first the designators of parts with two contacts that a machine
  solders, then those of its larger parts, then those of parts soldered by hand, last the texts of
  the source. The placement leaves room for the names of connectors. `fab` names the parts whose designator
  found no room; the machine goes by the placement list and does not miss it. Letters never get
  smaller than `silk-text`.
- The dot beside pin 1 and letters are never cut, and letters lie over nothing else that
  is printed. With a `mask-margin` the dot makes way for the larger openings of its part. It also
  makes way for the hole of a via, to 0.1 mm beside it (an estimate), up to 0.8 mm and as long as it stays at pin 1; where there is no
  room, `order.md` names the part among what nobody has verified. Lines
  of a footprint may be cut.
- `power-track` is what supply tracks get from 1 mm beyond a pad on. Whether that
  suffices is decided by the computed voltage drop and current density.

**Builds.** What boards of more than two layers are pressed from, as the factory publishes it,
millimetres and relative permittivity. Copper outside is 35 or 70 um, inside 15.2 um, half an
ounce. The first build of each number of layers is the one that is made if nobody asks.

| build | from the component side down |
|---|---|
| JLC04161H-7628 | prepreg 0.2104 (4.4), core 1.065 (4.6), prepreg 0.2104 |
| JLC04161H-3313 | prepreg 0.0994 (4.1), core 1.265, prepreg 0.0994 |
| JLC04161H-2116 | prepreg 0.1164 (4.16), core 1.265, prepreg 0.1164 |
| JLC04161H-1080 | prepreg 0.0764 (3.91), core 1.265, prepreg 0.0764 |
| JLC06161H-3313 | prepreg 0.0994, core 0.55, prepreg 0.1088 (4.16), core 0.55, prepreg 0.0994 |
| JLC06161H-7628 | prepreg 0.2104, core 0.4, prepreg 0.2028, core 0.4, prepreg 0.2104 |

All are boards of 1.6 mm. Six layers get gold and no tin.

**Layers.** On two layers tracks run on both, and ground fills both. On four the second belongs
to ground and carries no track, the third to the supplies; signals run on the outer two and
cross the third only where that saves a long way. On six the layers are signals, ground, signals,
supplies, ground, signals. Vias go through the whole board.

**Pours.** Ground fills what is left on every layer that is not for supplies. There every supply
with more than one pad has an area, those with the fewest pads first: it reaches up to 2.5 mm
from the copper of its net, and the last one gets the rest. A pour keeps `clearance`,
`hole-clearance` and `edge`. From the free area only what is more than `track` + 0.02 mm
wide remains: the area shrunk by half of that, pieces without a pad or via of the net
dropped, grown again and cut with the free area. Surface pads and vias
are joined solidly. Pads with a hole get four spokes, `power-track` wide, across a gap
of `clearance`: solid copper on both sides takes the heat away from the iron. `drc`
measures along the middle of the gap. Copper of the area may cover six times
`power-track` there, as a spoke covers one and a half times its width at a corner. Where a
track leads from the pad into the area already and would leave less than 0.12 mm beside a
spoke, there is none; a via of the net less than 0.12 mm beside such a pad gets a spoke of its
own. Curves become polygons that err by at most 0.005 mm, away from other
copper.

**High currents.** A net whose `amps` ask for more than `track` is laid like a supply, whether the
source gives it a voltage or not; only an area in the layer for supplies belongs to those with
a voltage, as a node that switches must not be spread there. A net whose `amps`, stated or found in the scenarios, need more than one supply
track gets an area on the layers outside. Before anything is routed, room is set aside for it along the ways between its contacts
that get least warm: parts with at least 1.5 mm2 of pads on the net, and smaller ones whose
package says that they pass more than a supply track carries (`max` of the pins, or `amps` in
`rating` for a pin of a supply or one between which and another a current flows for good). The room is a tenth wider
than IPC-2221 asks for 10 K, up to 10 mm, for all of `amps` or for what the contacts beyond it are
made for (`max` of their pins), and goes to both sides where one is too narrow, with
as many vias as the current needs around the pads where it changes the side. Tracks of others may
cross it, for a price. Tracks of the net that only close a ring with its areas are taken away: a
narrow piece of copper that is the shortest way gets more current than it stands. Its pads with a
hole are joined solidly, as a spoke would be the narrowest place. Where the current has to change the side at the tab of a transistor, by far the
largest pad of its part, vias with holes of up to 0.3 mm go into the tab itself: beside it there is
seldom room for enough of them. Opinions differ about that. TI does it (SLVA959B) and ST warns only
of large holes (AN6217); Wolfspeed advises against it for D2PAK, as solder runs into the holes.
Whether the copper suffices is told by the computed temperature, P003. The best layout is judged
the same way before it is final, with all of `amps` going from each contact of the net to every
other but capacitors, as far as the contacts are made for it and the runs have shown. Where the
formula for a track by itself says more than 25 K, the temperature of this copper on this board is
solved, as it is for P003. While it stays above that, the same places are
routed again, four attempts at a time and at most five times: tracks of others pay more within
2 mm of a hot place, nets that got hot have their room planned first, and a piece of an area
narrower than 1.5 mm there is taken out if everything stays connected without it. What is cooler,
with no more missing and no more wrong, stays. If that does not help, the parts get other places.

**Pins that measure** (`sense`) are nets of their own while tracks are laid: each ends in a short
track that leaves the pad named after `at`, on the side of the other pads of that part if there is
room, and all other copper of the net keeps its distance to it as to any other net.

**Tracks** end in the middle of pads. None runs between two surface pads of a part that are
closer than `track` + 2 x `clearance`, whatever its net: it would look like a solder bridge.

## Enclosure

Two printed parts and one plunger per button. Heights are counted from the component
side of the board. What cannot be made is refused with M001, which says what to change.

- **Split.** The wall of the base ends at the surface of the board, the lid carries the
  rest. Openings for plugs are notches in both, so sockets may stand out over the edge,
  the board drops in from above, and both parts print without support: the base on
  its floor, the lid on its top.
- **Screws** come from below, through floor, standoff and board, into posts of the lid.
  Pilot holes are 0.84 of the thread. Standoffs and posts stay 0.2 mm inside `keepout`, slits
  narrower than 0.8 mm between them and the walls are filled. Heads are flat and round
  (ISO 7380 and what shops sell like it: M2 3.5 x 1.3 mm, M2.5 4.7 x 1.5, M3 5.7 x 1.65) and
  sunk into the floor, with a ring around them where it is too thin. The length is the
  shortest usual one with two diameters of thread in the lid. Where none fits the heads sit
  deeper, in steps of 0.5 mm, unless a part or a plug is in the way of the ring; and where
  that does not help one diameter will do. At least two screws are needed (C036), all of one
  thread, and 0.8 mm between the holes for their heads.
- **Ears** (`ears`) lie level with the floor and are 3 mm thick, or as thick as the floor if that is thicker.
  The hole is its own width and 0.5 mm away from the wall, 3 mm of plastic are around it. Above them it is free, so that a
  screwdriver gets there. `limits` counts them.
- **Words** (`text`) are cut 0.4 mm deep with strokes of 0.8 mm, so a capital letter is at least 4.8 mm high. What is too narrow for
  the nozzle between two strokes is cut away with them. They keep 0.8 mm away from whatever goes through the wall.
- **Magnets** (`magnet`) sit in a round seat that is 0.2 mm wider than they are and 0.1 mm deeper, behind a skin of 0.8 mm and with a wall of 0.8 mm
  around them. No bridge is needed for that, the magnet pulls itself onto the skin, and it cannot get lost.
- **Doors** (`door`) are plates as thick as the wall with 0.2 mm of air around, and a tab at both ends of the longer side. Each tab is pulled by a
  screw against a boss, with its head sunk in, and only the tabs lie on something: a ledge around the hole would hang in the printer. The screws cut
  their thread into the plastic, at least one diameter deep, and two where there is room.
- **Openings** follow the parts, on whichever side these stand: what is on the solder side
  looks out through the floor. Plugs go through the side wall. Their openings are as large as
  the package says, which includes the grip of the cable, so those of two sockets must not
  overlap; up to 0.1 mm of the height is given up to keep 0.8 mm of the lid above. Windows and
  button holes are never cut short, and two windows less than 0.8 mm apart become one. Light
  holes, air slots (1.2 mm wide, 1.2 mm apart) and sound holes (1.2 mm, 2.2 mm from one to the
  next) make way for walls, screws and windows down to half of their area. Lights in a row share
  a slot.
- **Buttons.** Where the actuator is more than 1 mm below the outer face of the lid,
  there is a plunger: a shaft 0.4 mm thinner than the hole, from 0.2 mm above the
  actuator to 1 mm above the lid, with a collar 0.1 mm under the lid that keeps it in. Where
  there is little height the collar sits in a pocket of the lid. In the floor a plunger ends
  flush, so that the device does not stand on it. `nihilo_geom::plunger` has the sizes: the
  placer leaves the collar its room beside parts, walls, posts and other plungers, wherever
  the source leaves it the choice.
- **Printing.** Nothing is thinner than 0.8 mm, nothing overhangs by more than 45 degrees
  except bridges of up to 10 mm. Over the head of a screw the hole narrows in steps: strands
  beside a slot, others across it, then the corners.
- Sizes come from `Design::stack`, `Design::outer_mm` and, with what stands out of the lid,
  `Design::size_mm`, so `check` and the finished solid agree.

STEP files are exact solids of planes and cylinders in millimetres, STL files the same
shape within 0.01 mm. The coordinates are those of the board, z counted from its
component side.

### Production test

What the test measures by itself needs no word in the source: resistance and capacitance of
every contact, the diodes in the chips behind it, neighbours against each other, buttons held down, voltages, currents, and
whether the big parts are there. What it asks of the
firmware and of a person comes from the scenarios, and only from these:

| in a scenario | at the jig |
|---|---|
| `expect term "..."` before anything is done | the board has to say it after its start |
| `at .. send term "..."` | the jig types it, to the terminal that the scenarios have most to do with; a `SerialNode` or a `PairNode` (RS-485) of `world/serial-node` counts as one. If the board says nothing by itself, the jig waits before the first line as long as the scenario does |
| `at .. press sw`, `set sw.pressed` | the operator does it |
| `set` of a temperature above 35 °C, of a humidity above the usual | hot air, or a breath, on that sensor |
| `set` of a stimulus whose package says `hand "Hold the magnet at {}." "..."` | the operator does that |
| `expect term "..."` between one act and the next | the jig waits for it, one and a half times as long; of several lines only for those that have not come before |
| `expect` of a current through, or the light of, a LED or a sounder; `frequency`; `lit` of a display | the operator is asked what is to be seen or heard |

- `at 0s set` of a part of `harness`, and `ambient` at 0 s, are skipped: the jig feeds the board.
- Anything else ends the scenario for the test, and what comes after it is lost (`Q011`). So
  commands belong into scenarios that do nothing but `send` and `press`.
- A resistance that climbs, because something behind a diode or a transistor fills, says after how many
  seconds to read it. Its limits hold from then on, however late it is read; where the climb has no
  end in sight there is no upper limit, and the step finds shorts only.
- `expect volts` gives no step: contacts are measured anyway.
- Of a scenario with several devices the test takes one line that the first passes to the second.
- A step stays only if all good boards pass it (`Q005`), if it finds a mistake that no other one
  finds, and if there is time for it (`Q006`).
- A part that complains on good boards and not on the usual one is named (`Q013`).
- The report counts apart the mistakes that no instrument shows, wherever it touches the board: only somebody
  who looks at the solder finds them.

The operator puts a plug into every socket, for a soldered socket is one through which the current goes. Buy the
mating plugs of `test/jig.md` once and lead every contact out on a wire. Nets without a test point or a round hole get
spots of bare copper on the solder side where there is room, 1 mm wide; they cost nothing at the factory. `test-points none`
in `board` does without them. Of a net that stays out of reach although it would be worth a contact, `Q014` tells.

The jig talks through a serial adapter at two contacts. If no scenario expects or sends anything at a
`Terminal`, but at a `Computer` that opens the serial port the board has over USB, a cable goes into the
socket of the board and stays there during the whole test. Cut its 5 V wire: the jig feeds the board, and must
see all of its current. `test.py` takes the port that was not there before the board had power, or the one
under `port` in station.json, finds it again after a reset, and starts the clock of a step when the port is open.
Of a socket that the cable stays in, the other row of contacts and those that carry no data stay untested.

Machines type without a pause, one line right after the answer to the last. A device that needs
a while in between should answer when it is ready, not before.

### Jig

Five printed parts hold a finished board on the contacts of the test plan, without screws
and with nothing to drill: `jig-foot`, a frame with room for the wires; `jig-bed`, in which the
board lies between a rim and on pins through its screw holes; `jig-clamp`, which presses it
down around the screws and between the parts; and two bars, `jig-key-1` and `jig-key-2`,
that go through the four posts of the bed and hold the clamp. `test/jig.md` tells how it is
printed, put together, wired and used, and what to buy.

- **Contacts** are the size sold as P75 with receptacles R75. Those are pressed into the holes
  until they are flush with the rings around them, 2.6 mm below what the contact touches,
  and 3 mm beside something high. A contact of either common make is pushed in by 1.1 to 2 mm
  then. Two on the same side need 2.4 mm from middle to middle.
- **One way.** The board does not go in turned or upside down: a pin finds no hole, or a part
  stands on a pillar that the right board leaves free. If only the clamp can tell, it does
  not go down. The clamp itself fits over the posts in one way.
- Plugs reach their sockets while the board is held, and displays, lights and buttons stay
  open to the operator; a contact right beside a light takes less than half of it. The
  opening over a button is 12 mm wide, for a finger, or 8 mm or just as wide as the button
  where more would leave too little of the clamp.

- **The air.** If the firmware reports what a sensor measures, `test.py` asks once, before the
  first board, what a thermometer or hygrometer beside the jig shows, and holds the numbers of every
  board against that. One that disagrees is not bad before somebody has measured the air again, for
  it changes during a day. Whoever has no such instrument presses Enter: boards then only have
  to say what is possible in some room, so a sensor that is 10 K off passes, and the list
  of results says `not compared` for each of them.

A contact with which no jig can be made is left out for another pad of its net, or its net stays
untouched (Q008). Ground, the supplies and the lines of the tools and the terminal are not given up for a jig.

What cannot be made is told with M002. The device can be made all the same, so the package is
written, without a jig. `fab`, `order.md` and `test.py` say so, and `test/jig.md` then tells how to hold
the contacts by hand, and what to change for a jig.

## What nets ask of their copper

`net .. amps .. volts ..` and `pair` in the source lead to these numbers, which stand in
`report.md`. The code is `nihilo_geom::classes`.

- **Width by current**: a track gets 10 K warmer than the board by IPC-2221, amperes =
  k x kelvin^0.44 x (square mils)^0.725 with k = 0.048 outside and 0.024 inside. 1 A needs 0.30 mm
  of 35 um copper outside. What takes many millimetres is a matter for areas.
- **Vias by current**: Texas Instruments, SLVA959B: 0.55 A for a hole of 8 mil, 0.81 for 10,
  0.84 for 12, 1.1 for 16 and more.
- **Distance by voltage**: nothing beyond `clearance` up to 30 V. Then table 6-1 of IPC-2221, as
  [pcb-toolkit](https://docs.rs/crate/pcb-toolkit/latest/source/src/spacing.rs) has it. Copies of
  the table differ; these are the wider numbers, and bare pads never get less than covered copper.

  | up to | inside | under the mask | between bare pads |
  |---|---|---|---|
  | 100 V | 0.1 mm | 0.3 mm | 0.64 mm |
  | 150 V | 0.2 mm | 0.8 mm | 0.8 mm |
  | 300 V | 0.2 mm | 0.8 mm | 1.25 mm |
  | 500 V | 0.25 mm | 1.6 mm | 2.5 mm |

  The router and the areas keep these distances of their own accord; other nets stay at `clearance`.
  They go by the voltage and the `volts` of a net in the source, and by more if a scenario has shown it, rounded up to two
  digits; F010 and KiCad's rules hold the board to the source, P011 to the scenarios.
  Pins of one part are as close as their maker made them, and so may be the tracks that leave them:
  within 0.25 mm of its own pad a track needs only `clearance` to the pins beside it. The placer
  does not know of it yet: where pads of two parts come too close, F010 says so.

  This is about sparks and leakage on a working board. It is not the insulation that protects
  people from mains voltage; no device here has any. The KiCad project has the same distances as
  rules of its own; a test holds both checks against each other, 0.01 mm to either side of the limit.
  For the tracks at the pins KiCad's rule is wider than ours: it cannot measure from the pin, and
  takes all tracks that touch the courtyard of the part.
- **Filled again in KiCad** the copper areas can get necks that KiCad's own check then calls `connection_width`. They
  are KiCad's: the areas in the files that we hand over have none, and a test asks its check about every one of them.
- **Pairs**: the potential is solved in the cross section, for each layer on its own, with an
  unbroken plane on the next layer, inside on both next ones,
  ground beside the pair as far away as `clearance`, and the solder mask as 0.02 mm with a
  permittivity of 3.8, which is a usual value and not the factory's. Two tracks as close as
  `clearance` allows get the width that gives the ohms; if `track` is too wide for that, they move
  apart. Tests compare the solution with Cohn's exact one for strips between two grounds (1955) and
  with the formula of Hammerstad and Jensen for a single track (1980): within 1 %; and for the
  forms that boards of four and six layers get with `atlc`, a field solver of others: within 2 %.
  They are laid before everything else, only in layers next to an unbroken plane of ground (on two
  layers in both), with vias side by side and ground beside them, and with detours where one would
  become longer by a quarter of what `within` allows. Leaving the form for up to 3 mm between two
  places that have it, for vias or a detour, counts as part of the pair, and so do 3 mm for each pad.

## Cost

`cost` adds what one device takes at the quantity asked for: parts, smallest orders
included; bare boards; assembly; printed plastic; screws. Not included are shipping,
customs, taxes, spare parts for the feeders, the test jig and the work of whoever puts it
together.

**Assembly.** For the whole order:

| US dollars | Economic | Standard |
|---|---|---|
| setup and stencil, one side | 8.18 + 1.53 | 25.56 + 8.21 |
| the other side | not offered | the same again |
| per part number, class Basic | 0 | 1.53 |
| per part number, class Extended | 3.07 | 1.53 |
| surface joint | 0.0016 | 0.0016, from 50,001 on 0.0013, from 100,001 on 0.0012; at least 0.48 per board |
| joint soldered by hand | 0.0164, from 10,001 on 0.015, from 30,001 on 0.012; and 3.58 once | the same |
| packing | - | 0.50 |
| Confirm Parts Placement | 0.45 | 0.45 |
| board larger than 650 cm2 | 57.46 | 57.46 |

A lower price holds for all joints of the order. Part numbers count once however many
parts have them, and not at all if they have leads only, which need no feeder. Leads in
plated holes are joints by hand, the shell tabs of a USB socket too. The class "Preferred
Extended", which costs nothing with Economic, is not known to the packages and counts as
Extended.

**Which service.** Economic takes parts on one side, no part marked `standard-only`,
boards from 10 x 10 to 470 x 500 mm, and of these:

| thickness | colour | finish | pieces |
|---|---|---|---|
| 0.8 mm | green | tin, with or without lead | 2 to 30 |
| 1.0 and 1.2 mm | green, black | tin, with or without lead | 2 to 30 |
| 1.6 mm | green | any | 2 to 50 |
| 1.6 mm | black | tin, with or without lead | 2 to 50 |
| 1.6 mm | blue, purple | tin, with or without lead | 5 to 30 |
| 1.6 mm | red, white | tin with lead | 5 to 30 |

Everything else is Standard, up to 460 x 500 mm, which adds rails of 5 mm on two sides
and brings boards to at least 70 x 70 mm. Neither puts parts on a single board. Where the
order is for fewer than Economic takes, the few more are cheaper than Standard: three blue
boards are ordered as five.

That was for two layers. Of four it takes green ones only: 2 to 30 of 1.0 mm and 2 to 50 of 1.2 mm with
tin, 2 to 50 of 1.6 mm with any finish. Of six layers it takes 2 to 30 green ones of 1.6 mm with gold, and
of four and six layers only the usual build. The table on its page, as we read it on 2026-12-25, does not
say which row belongs to how many layers; this follows from the order of the rows, which begin again at
1.0 mm, and gold is the only finish of six layers.

**Bare boards.** Two layers, 1.6 mm, green, quoted for 100 x 100 mm:

| pieces | engineering | area | film | tin without lead | gold |
|---|---|---|---|---|---|
| 5 | offer: 2.00 | - | - | 1.30 | 17.70 |
| 10 | offer: 5.00 | - | - | 1.60 | 18.90 |
| 30 | 4.00 | 28.90 | - | 2.50 | 23.50 |
| 100 | 8.00 | 74.60 | 2.80 | 10.00 | 39.70 |

The offers hold up to 100 x 100 mm and for 5 and 10 pieces; no fewer than 5 are sold.
Beyond them area and film go by the area, which quotes for 50 x 50 and 80 x 60 mm confirm
to 0.10. Between 30 and 100 pieces the rates are interpolated, further on they stay. The
finish of boards smaller than 100 x 100 mm is taken as if they were that large, because
nobody has asked: it is too high rather than too low. For other colours and thicknesses
no price is known; the item says so.

**Boards of four and six layers** nobody has asked a quote for. This is published:

| layers | 5 pieces up to 100 x 100 mm | 100 pieces |
|---|---|---|
| 4 | "from" 7 (the factory) | 106.30 for 100 x 100 mm (the factory, March 2024) |
| 6 | "from" 35 (the factory) | 670 to 950 for 100 x 80 mm (a competitor about the factory) |

Up to 5 small boards cost what stands in the first column. Everything else is an estimate from
the second, for six layers from the middle of it: other numbers and sizes cost in proportion to
what two layers would, without their finish. The item says that it is an estimate, and a report
with the price of 2024 is as old as that. Gold on four layers and a build that is not the usual
one are named as unknown.

**Plastic** is counted as if it were printed solid, material only: PLA 1.24 g/cm3 at
19.99 a kilogram, PETG 1.27 at 20.99, ABS 1.04 at 19.99, ASA 1.07 at 29.99. Every `solid` of the source
counts the same if it is printed in one of these, as often as the assemblies have it; for the others no price is known, and the
report names them. **Screws**
cost 0.0069 from 50, the smallest order, 0.0064 from 500, 0.0054 from 10,000.

**A machine of several boards** is an order for each kind of board, with as many pieces as the
machines need of it, and each costs what it costs alone: the factory buys the parts of every order
for itself. Parts and screws that a person buys are bought once for all boards, and only they get
the price of the larger number. One table lists all parts with the boards they are on.

Every item of the report says how it came about and from which day the number is. All
prices here are of 2026-12-23; a report is as old as the oldest price in it. A part
without a price is named, not counted as nothing.

## Ordering

No factory we know of takes an order for an assembled board through an interface that
is open to everyone. `nihilo deploy` therefore prepares the order, and a person places
it. `order.md` leads somebody who has never done it from the upload to the first device:
which file goes where, what to choose in every field, what to compare in the viewer, in
the list of parts and in the preview of the placement, what it will cost and how that
comes about, what to buy and solder oneself. Its remarks are ready to be copied, and only
those that are needed, because orders with a remark wait longer:

- "Solder mask bridge is required." when any web is narrower than 0.2 mm;
- for the Standard service, which two edges may carry the rails, namely those over which
  no part reaches.

What no factory of boards makes stands in a table of its own: the printed case, each `solid` and the screws of an
`assembly`, with file, material and pieces. Nobody quotes a price for them; the cost has the plastic of printed ones
and names the rest.

It asks for "Confirm Parts Placement". Parts with a direction are listed by how sure
their angle is, first those that nobody has seen in the preview, each with what to look
for: where pin 1 or the opening of a socket has to be. At the end stands what nobody has
verified.

## Known gaps of these facts

- Plated slots: the capability table allows 0.5 mm, two articles say 0.65 mm. The shell
  slots of our USB socket are 0.6 mm wide.
- Holes without copper: the capability table wants them in the outline, the factory's
  newer guide for KiCad has them in a drill file of their own, as we do. Slots without
  copper "will be missed" outside the outline, says a third page. Ours would be in the
  drill file; no part of the library has one, and `order.md` warns of it.
- No page gives a distance from an ordinary hole to the edge of the board.
- No page says from which corner of the board the placement list counts. The tools the
  factory recommends count from the origin of the Gerber files, as we do.
- Parts to edge: 0.3 to 2.5 mm, depending on the page. Sockets reach over the edge on
  purpose. Holders for such boards cost 16.42 (below 30 boards), 24.63 (below 100) or
  41.04; no page says that our USB socket needs one.
- X-ray pictures are taken of parts whose joints lie under them: 1.64 apiece up to 10,
  0.82 up to 50, 0.49 up to 200, 0.33 beyond. Whether of the SHT40, no page says.
- Packing: 0.50 is taken as once for an order. The page does not say so.
- What it costs to dry parts that take up water, such as the WS2812B, is not public.
- Prices are quotes of one day. Those for 5 and 10 boards are a special offer. No quote
  has ever been made for an assembled board of ours.

## Sources

JLCPCB: [capabilities](https://jlcpcb.com/capabilities/pcb-capabilities),
[assembly capabilities](https://jlcpcb.com/capabilities/pcb-assembly-capabilities),
[assembly prices](https://jlcpcb.com/help/article/pcb-assembly-price),
[what counts as a joint](https://jlcpcb.com/blog/reduce-pcb-assembly-cost-prototype),
[how an order for assembly is placed](https://jlcpcb.com/help/article/how-do-i-place-a-pcba-order),
[rails](https://jlcpcb.com/help/article/how-to-add-edge-rails-fiducials-for-pcb-assembly-order),
[tooling holes](https://jlcpcb.com/help/article/how-to-add-tooling-holes-for-pcb-assembly-order),
[ordering](https://jlcpcb.com/help/article/instructions-for-ordering),
[preparing Gerber files](https://jlcpcb.com/help/article/gerber-files-preparation),
[Gerber and drill files from KiCad](https://jlcpcb.com/help/article/how-to-generate-gerber-and-drill-files-in-kicad-9),
[BOM and CPL](https://jlcpcb.com/help/article/advice-for-bom-and-cpl-files-preparation),
[room between parts](https://jlcpcb.com/help/article/minimum-spacing-for-smd-components),
[terms of assembly](https://jlcpcb.com/help/article/terms-and-conditions-of-jlcpcb-assembly-service),
[quote page](https://cart.jlcpcb.com/quote).
Ucamco: [Gerber format 2026.05](https://www.ucamco.com/files/downloads/file_en/554/gerber-layer-format-specification-revision-2026-05_en.pdf),
[XNC drill format 2021.11](https://www.ucamco.com/files/downloads/file_en/452/xnc-format-specification-revision-2021-11_en.pdf).
Placement angles: worked out in December 2026 from the drawings of the part numbers in the library
of EasyEDA, and unconfirmed. Those marked `seen` were compared with previews published by
[kicad-jlcpcb-tools](https://github.com/Bouni/kicad-jlcpcb-tools). EasyEDA's terms do not allow
programs to read its library: the angle of a new part comes from the assembler's preview, looked at
by a person.
Filament: [MH Build Series](https://www.matterhackers.com/store/c/1kg-filament-spools).
Screws: LCSC C39675880.
