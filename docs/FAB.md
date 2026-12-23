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
                        <name>.kicad_pcb and .kicad_pro
  mechanics/            base, lid, one plunger per button: .step and .stl
  firmware/             <name>.bin and .elf, exactly what was simulated
  report/               results of check, sim, redteam, heat, copper, cost
  test/                 test plan, script for the operator, jig: .step and .stl
```

It is written completely or not at all. An error at any stage, a scenario that
fails, an attack that is not tolerated: no package.

## Board files

Coordinates are those of the layout: millimetres, lower-left corner of the board at
(0, 0), y up, the same in all files, bottom layers not mirrored.

**Gerber.** RS-274X, format 4.6, metric. All nine files are always written. A bottom
mask left out because nothing sits there would come back as a board covered with
mask, test points included.

| file | content | `TF.FileFunction` | polarity |
|---|---|---|---|
| `.GTL` `.GBL` | copper | `Copper,L1,Top` `Copper,L2,Bot` | Positive |
| `.GTS` `.GBS` | openings in the solder mask | `Soldermask,Top` `Soldermask,Bot` | Negative |
| `.GTO` `.GBO` | silkscreen | `Legend,Top` `Legend,Bot` | Positive |
| `.GTP` `.GBP` | solder paste | `Paste,Top` `Paste,Bot` | Positive |
| `.GKO` | outline | `Profile,NP` | - |

The attribute wins over the file name, so it has to be right. The outline is one
closed contour, 0.15 mm wide, whose centre is the edge. There is exactly one outline
layer, and nothing else is on it.

**Drill.** Excellon 2, `METRIC`, with decimal point, absolute, diameters of the
finished hole. `<name>-PTH.drl` has vias, plated holes and plated slots,
`<name>-NPTH.drl` everything unplated. A slot is `X..Y..G85X..Y..` between the centres
of its two round ends, length minus width apart, with the width as tool.

**What goes where.**

- Mask openings are the pads grown by `mask-margin`, and unplated holes grown by
  0.1 mm. Vias stay covered.
- Paste is printed on the pads that ask for it. The factory adapts the openings to
  its own stencils.
- Silkscreen: the strokes and pin-1 dots of the footprints, reference designators
  and texts. Strokes are cut back to 0.15 mm from every mask opening and from the
  outline, lines are at least 0.15 mm wide and letters 1 mm high. A pin-1 dot must
  not be cut: when it contradicts the placement list, the factory believes the dot.

**Archive.** `<name>-gerber.zip` holds the nine Gerber and the two drill files and
nothing else. Names consist of letters, digits, `-`, `_` and `.`.

## Assembly files

`<name>-bom.csv`, one line per part number:

```
Comment,Designator,Footprint,JLCPCB Part #
100nF,"C1,C2,C5",C0603,C14663
```

`<name>-cpl.csv`, one line per part:

```
Designator,Mid X,Mid Y,Layer,Rotation
C1,12.4000,8.1000,T,90
```

The factory places what is in both files. Parts fitted by hand, their accessories
and parts without an LCSC number are in neither; test points are bare copper.
`purchase.csv` lists everything there is to buy, with quantity and price.

The assembler does not look at our land pattern. It puts its own drawing of the part
number at the given place and angle. How that drawing lies on our pattern is stated in
the package as `cpl`: its centre `(cx, cy)` and the angle `k` to add. With a part
placed at angle `a`:

- `Mid X`, `Mid Y` = the point `(cx, cy)` of the footprint, on the board.
- `Rotation` = `a + k` on the component side, `k - a` on the solder side, modulo 360.

`Placement::cpl` computes both. The angle belongs to the part number, not to the name
of the footprint: two voltage converters in SOT-23-5 need 270 and 180. Those in our
packages were found by laying the drawings of the factory's library over our pads; the
comments there tell which of them somebody has also seen in the factory's preview.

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
| surface pad | from the package | 0.25 |
| copper to a hole of another net, plated or not | 0.2 | 0.2 |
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
  to lie in the pad. Beside a pinhole there is none, a hole in the copper that is nowhere
  wider than a track.
- No two nets touch. Nets are read from the copper, not from the layout's own claims:
  a track that hangs only on pads of another net belongs to that net.
- Keep-outs of the footprints hold for tracks, vias and pours of everybody; pads of
  the part itself, and a track that ends on such a pad, are allowed. The track has the
  shortest way from the pad to the rim of the keep-out, and 0.2 mm around that.
- The room for the head of a screw, `BoardHole::keepout_mm` wide, is a keep-out for all
  copper on both sides.
- An unplated hole stays 0.3 mm away from the edge of the board: the outline is milled to
  0.2 mm and the hole drilled to 0.075 mm, and something has to be left between them.
- Vias stay covered: between the hole of a via and a surface pad of its own net there are
  0.1 mm of solder mask, white or black 0.13. Solder that runs into the hole is missing at
  the pad, and the factory does not answer for it.
- Parts stand where [`nihilo_geom::place`](../crates/nihilo-geom/src/place.rs) lets
  them, and every placement wish of the source is kept. Without `bottom` a part stands
  on the component side.
- A part whose footprint has an `edge` reaches through an edge of the board, wished or not:
  it faces the edge and ends at most 0.2 mm inside it, as exactly as outlines are milled.
- Texts of the source are printed where it puts them. One that is `near` a pin is closer
  to a pad of this pin than to any other pad of the part.
- The dot beside pin 1 and letters are never cut, and letters lie over nothing else that
  is printed. Lines of a footprint may be cut.
- `power-track` is what supply tracks get from 1 mm beyond a pad on. Whether that
  suffices is decided by the computed voltage drop and current density.

**Pours.** Ground fills what is left on both layers. A pour keeps `clearance`,
`hole-clearance` and `edge`. From the free area only what is at least `track` wide
remains: the area shrunk by `track / 2`, pieces without a pad or via of the net
dropped, grown again by `track / 2` and cut with the free area. Surface pads and vias
are joined solidly. Pads with a hole get four spokes, `power-track` wide, across a gap
of `clearance`: solid copper on both sides takes the heat away from the iron. `drc`
measures along the middle of the gap. Copper of the area may cover six times
`power-track` there, as a spoke covers one and a half times its width at a corner.

## Enclosure

Two printed parts and one plunger per button. Heights are counted from the component
side of the board.

- **Split.** The wall of the base ends at the surface of the board, the lid carries the
  rest. Openings for plugs are notches in both, so sockets may stand out over the edge,
  the board drops in from above, and both parts print without support: the base on
  its floor, the lid on its top.
- **Screws** come from below, through floor, standoff and board, into posts of the lid.
  Pilot holes are 0.84 of the thread, heads are sunk into the floor. Standoffs and posts
  stay within `keepout` of the hole. At least two screws are needed (C036).
- **Openings** follow the parts: plugs through the side wall, 0.2 mm larger all round
  than the shell; windows, light holes, air slots and sound holes in the lid.
- **Buttons.** Where the actuator is more than 1 mm below the outer face of the lid,
  there is a plunger: a shaft 0.4 mm thinner than the hole, from 0.2 mm above the
  actuator to 1 mm above the lid, with a collar under the lid that keeps it in.
- Sizes come from `Design::stack` and `Design::outer_mm`, so `check` and the finished
  solid agree.

STEP files are exact solids of planes and cylinders in millimetres, STL files the same
shape within 0.01 mm. The coordinates are those of the board, z counted from its
component side.

## Cost

`cost` adds what one device takes at the quantity asked for: parts, smallest orders
included; bare boards; assembly; printed plastic; screws. Not included are shipping,
customs, taxes, spare parts for the feeders and the work of whoever puts it together.

| US dollars | Economic | Standard |
|---|---|---|
| setup and stencil, one side | 8.18 + 1.53 | 25.56 + 8.21 |
| each further side | not offered | the same again |
| per part number, class Basic | 0 | 1.53 |
| per part number, class Extended | 3.07 | 1.53 |
| surface joint | 0.0016 | 0.0016, at least 0.48 per board |
| joint soldered by hand | 0.0164, and 3.58 once | 0.0164, and 3.58 once |
| packing | - | 0.50 |

Economic assembly takes 2 to 50 boards of 1.6 mm with parts on one side, green or
black (blue and purple, or red and white with leaded finish: 5 to 30), and no part
marked `standard-only`. Everything else is Standard, which adds rails of 5 mm on two
sides and brings boards to at least 70 x 70 mm.

Bare boards up to 100 x 100 mm, green, tin finish without lead: 5 for 3.30, 10 for 6.60;
from there on the price goes by area.

Every item of the report says how it came about and from which day the number is.

## Ordering

No factory we know of takes an order for an assembled board through an interface that
is open to everyone. `nihilo deploy` therefore prepares the order, and a person places
it. `order.md` tells what to choose: colour, finish, thickness, quantity, assembly
service and side, and what to write into the order remark:

- "solder mask bridge is required" when any web is narrower than 0.2 mm;
- which two edges may carry the rails, namely those over which no part reaches.

It also asks for "Confirm Parts Placement" and lists the parts whose angle is
calculated but has never been seen in the preview.

## Known gaps of these facts

- Plated slots: the capability table allows 0.5 mm, two articles say 0.65 mm. The shell
  slots of our USB socket are 0.6 mm wide.
- No page gives a distance from an ordinary hole to the edge of the board.
- Parts to edge: 0.3 to 2.5 mm, depending on the page. Sockets reach over the edge on
  purpose.
- Prices are quotes of one day. Those for 5 and 10 boards are a special offer.

## Sources

JLCPCB: [capabilities](https://jlcpcb.com/capabilities/pcb-capabilities),
[assembly capabilities](https://jlcpcb.com/capabilities/pcb-assembly-capabilities),
[assembly prices](https://jlcpcb.com/help/article/pcb-assembly-price),
[ordering](https://jlcpcb.com/help/article/instructions-for-ordering),
[preparing Gerber files](https://jlcpcb.com/help/article/gerber-files-preparation),
[Gerber and drill files from KiCad](https://jlcpcb.com/help/article/how-to-generate-gerber-and-drill-files-in-kicad-9),
[BOM and CPL](https://jlcpcb.com/help/article/advice-for-bom-and-cpl-files-preparation),
[terms of assembly](https://jlcpcb.com/help/article/terms-and-conditions-of-jlcpcb-assembly-service),
[quote page](https://cart.jlcpcb.com/quote).
Ucamco: [Gerber format 2026.05](https://www.ucamco.com/files/downloads/file_en/554/gerber-layer-format-specification-revision-2026-05_en.pdf),
[XNC drill format 2021.11](https://www.ucamco.com/files/downloads/file_en/452/xnc-format-specification-revision-2021-11_en.pdf).
Placement angles: the drawings of the part numbers in the library of EasyEDA, compared
with previews published by
[kicad-jlcpcb-tools](https://github.com/Bouni/kicad-jlcpcb-tools).
