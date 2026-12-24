# Boards, power electronics, mechanics - long version

As of 2026-12-24. Read-only research in about 25 minutes: the repository was read, public pages were
read, one own calculation was run (`calc/z.py`, `calc/z2.py`). Nothing was built, compiled or ordered.
Line counts and hours are my estimates.

## 0. Decisions

1. Split `Layer` into *side of a part* and *number of a copper layer* first, alone, with two-layer output
   byte for byte as before. Everything else in copper waits for it.
2. Four layers = signals outside, whole ground on L2, supply areas on L3, through vias only. Signals inside
   come second, six layers third. No blind or buried vias.
3. Keep our own router (it already is negotiated congestion). Add net classes, a planned escape for
   QFN/LQFP, pairs as one wide track. Freerouting is the outside judge, never a part of the product.
4. ESP32-C3 as a module first. The bare chip only on four layers, as a copy of the maker's reference layout.
5. Power boards: extend the existing current and heat solvers to N sheets and to every net with a stated
   current. No new field solver in the product.
6. Mechanics need a boundary representation (faces, edges, STEP), because machined parts are only ordered
   from STEP. Try the crate `arris` behind an interface of our own for two hours; today's kernel of stacked
   slabs is the way back.
7. Parts are described in our own language: few named features, standard interfaces from packages.

## 1. What assumes two layers, one board, a rectangle, through vias

| Where | What |
|---|---|
| `crates/nihilo-ir/src/layout.rs:9-24` | `enum Layer { Top, Bottom }`, `ALL: [Layer; 2]`, `other()`, `index()`; one type for "side a part stands on" and "copper layer" |
| `crates/nihilo-ir/src/layout.rs:66` | `Via` has no first and last layer: through only |
| `crates/nihilo-ir/src/layout.rs:143` | `pad_layers()` returns `Layer::ALL` for leaded pads |
| `crates/nihilo-ir/src/design.rs:25` | one `board: BoardSpec` per design |
| `crates/nihilo-ir/src/design.rs:495-503` | width, height, corner radius, `layers: u8`, a single `copper_um` |
| `crates/nihilo-ir/src/design.rs:247,254` | nets are ground, power or signal; no class, pair, ohms, amperes |
| `crates/nihilo-ir/src/design.rs:621` | one set of design rules for the whole board |
| `crates/nihilo-lang/src/device.rs:50-56` | accepts only `layers 2` |
| `crates/nihilo-geom/src/place.rs:47` | `outline()` is a rectangle with round corners at (0, 0) |
| `crates/nihilo-fab/src/layout/route/raster.rs:14,16,47,101,227` | 0.1 mm pitch, at most 4e6 nodes a side, `tracks: [Vec; 2]`, `across()` flips the side, one raster for vias |
| `crates/nihilo-fab/src/layout/route/search.rs:10,23,54` | `DROP` = through the board, prices `[[u32; 2]; 2]`, `to_plane` |
| `crates/nihilo-fab/src/layout/route/scene.rs:26,40,61,227` | `on: [bool; 2]`, one poured net, analytic outline |
| `crates/nihilo-fab/src/layout/route/negotiate.rs:36,53` | one ground plane, `n = 2 * side` |
| `crates/nihilo-fab/src/layout/route/ground.rs:35-37,66`, `zone.rs`, `draw.rs` | two sides |
| `crates/nihilo-fab/src/layout/pour.rs:31` | `fill() -> [Fill; 2]` |
| `crates/nihilo-fab/src/drc/scene.rs:61`, `nets.rs`, `gaps.rs`, `keepout.rs`, `surface.rs` | `copper: [Vec; 2]` |
| `crates/nihilo-fab/src/gerber.rs:18-27,69` | nine fixed files, `Copper,L1` and `L2` |
| `crates/nihilo-fab/src/drill.rs:35` | `Plated,1,2,PTH` |
| `crates/nihilo-fab/src/kicad/board.rs:29-30,130,362,464` | `F.Cu`, `B.Cu`, one dielectric |
| `crates/nihilo-fab/src/cost.rs:165`, `order.rs`, `sheet.rs` | prices and texts for two layers |
| `crates/nihilo-physics/src/heat.rs:147`, `copper.rs:220`, `returns.rs:37` | `[Sheet; 2]` |
| `crates/nihilo-decompile/src/layers.rs:250` | D005: refuses more than two layers |

`Layer`, `[bool; 2]`, `other()` and `ALL` are mentioned most in fab (363), decompile (239), physics (74),
geom (55); `Layer` occurs in 67 source and 44 test files. Width, height and corner of the board are read in
about 37 source files (check, mech, physics, lang, lab, geom, fab, report): free outlines are a second,
separate change of the same size. `layout/place/model.rs` uses `[..; 2]` for sides of parts: that stays two.

### Steps

| Step | Contents | Lines | Hours |
|---|---|---|---|
| S0 | `Side` and copper layer number; stack-up in the design; net class (width, gap, neck, pair, ohms, amperes, volts). Proof: every existing example gives the same bytes | 700 | 3 |
| S1 | Four layers, L2 ground, L3 supply areas: pours inside with the maker's inner distances, pads end with a via on the plane (`to_plane` exists), rules, Gerber/drill/KiCad files, price, order, picture. KiCad (already a referee in `crates/nihilo-fab/tests/kicad`) judges it from the first hour | 1,500 | 6 |
| S2 | Raster with N layers: `tracks: Vec`, `across()` to every other layer, price per layer; signals on L3 beside the supply areas | 800 | 5 |
| S3 | Six layers: names, stack-up, price, ENIG only | 200 | 1-2 |

Cost of S2 in memory: 100 x 80 mm at 0.1 mm = 0.8 M nodes a layer, about 51 MB of spots for four layers.

### Router for 100-400 parts

State of the art, measured by PCBWorld (https://arxiv.org/abs/2607.05915, 679 open boards). Share of boards
that are complete and break no rule, best of five:

| | 31-100 pads (287 boards) | 101-2,103 pads (292 boards) |
|---|---|---|
| Freerouting | 0.77 | 0.48 |
| KiCadRoutingTools | 0.35 | 0.08 |
| OrthoRoute | 0.00 | 0.00 |
| best learned policy there | 0.45 | 0.02 |

On ten boards of 31-100 pads a GPT-5.4 agent finished none (0.65 of the smallest boards). So: algorithms
route, language models do not; and half of the large boards cleanly is as good as the best open program.
docs/STATUS.md: ours laid out a chain of lamps with 300 parts in two minutes on four cores; tangled boards
of that size were never tried.

Keep: PathFinder (https://dl.acm.org/doi/10.1145/201310.201328), exact distances, rip-up, several attempts
side by side. Add in this order:

1. Net classes, tracks that become narrow at a pad (neck), inner planes as targets.
2. Escape stage before the search: every pin of a QFN/LQFP straight out, then a via in staggered rows or a
   free end outside; grid of vias in the exposed pad. Room: at 0.5 mm pitch with 0.30 mm pads a 0.20 mm track
   keeps 0.25 mm to the neighbour; at 0.4 mm pitch with 0.20 mm pads it keeps 0.20 mm. Papers: escape as
   network flow https://peerj.com/articles/cs-499, https://core.ac.uk/download/4826802.pdf ; irregular
   packages, pairs and lengths, 100 % where Freerouting and Allegro fail
   https://scholars.lib.ntu.edu.tw/handle/123456789/732753 (abstract read only).
3. Pairs: search one track as wide as the pair, split it afterwards (idea of the median trace:
   https://arxiv.org/abs/2407.19195), a return via beside each pair of vias.
4. Equal lengths by meanders at the end. For USB full speed, CAN, RS-485 and SPI below 50 MHz not needed.
5. Coarse search first (tiles of 1-2 mm with capacities), so that far nets do not search the whole raster.

Not in 30 hours: push-and-shove. PathFinder with rip-up replaces it for a machine; it is a tool for people.

| Open program | Licence | Use |
|---|---|---|
| Freerouting https://github.com/freerouting/freerouting | GPL-3.0, Java | outside judge: we write DSN, it returns SES |
| KiCadRoutingTools https://github.com/drandyhaas/KiCadRoutingTools | MIT, Rust core | read and reuse with notice: fan-out, pairs, meanders |
| tscircuit autorouter https://github.com/tscircuit/tscircuit-autorouter | MIT, TypeScript | read: capacity mesh |
| OpenROAD / TritonRoute https://github.com/The-OpenROAD-Project/OpenROAD | BSD-3 | read: pin access |
| Topola https://docs.rs/crate/topola/0.1.0 | MIT | read: rubber bands in Rust |
| OrthoRoute https://github.com/bbenchoff/OrthoRoute | MIT | no use here |
| Boards: PCBench https://github.com/PCBench/PCBench | MIT for the set; each board has its own origin | test boards |

## 2. JLCPCB, December 2026

Rules: https://jlcpcb.com/capabilities/pcb-capabilities ; what costs extra:
https://jlcpcb.com/help/article/15-in-what-cases-will-there-be-charged-extra

| | Limit | Our default |
|---|---|---|
| Track/gap, 1 oz, 4+ layers | 0.09/0.09 mm (2 layers 0.10/0.10); 3.0-3.5 mil costs +20 % | 0.15/0.15 |
| Track/gap, 2 oz outside | 0.15/0.15 mm (2 layers 0.16/0.16) | 0.20/0.20 |
| Via hole/pad | 0.15/0.25 mm; 0.15 always costs more, 0.2 if the pad is below 0.45 | 0.3/0.5, dense 0.2/0.45 |
| Inner copper to a via hole / pad hole | 0.2 / 0.3 mm | the same |
| Track to a plated hole outside | 0.28 mm | 0.3 |
| Bridge of solder mask | 0.10 mm (black, white 0.13; 2 oz 0.20) | the same |
| Copper | outside 1 or 2 oz, inside 0.5 (default), 1, 2 oz | 1 and 0.5; power 2 and 1 |
| Via in pad, filled and capped | free from 6 layers, extra on 4 | none on 4 |
| Half holes at the edge | hole 0.5, 1 mm to the edge, 0.5 between; board 10 x 10, 0.6 thick | later |
| Slots | plated 0.35 (2 layers 0.5), without copper 1.0 mm | later |

Six layers: ENIG, no tin (https://jlcpcb.com/6-layer-pcb).

Stack-ups (https://jlcpcb.com/impedance), millimetres, 1.6 mm boards, inner copper 0.0152:

| Name | Outer prepreg | Rest |
|---|---|---|
| JLC04161H-7628 | 0.2104 (er 4.4) | core 1.065 |
| JLC04161H-3313 | 0.0994 (er 4.1) | core 1.265 |
| JLC04161H-2116 | 0.1164 (er 4.16) | |
| JLC06161H-3313 | 0.0994 | 0.55 / 0.1088 / 0.55 |
| JLC06161H-7628 | 0.2104 | 0.4 / 0.2028 / 0.4 |

Widths by my own two-dimensional field calculation with the parameters of their calculator
(https://jlcpcb.com/help/article/User-Guide-to-the-JLCPCB-Impedance-Calculator), under solder mask, 1 oz:

| | 50 ohm single | 90 ohm pair, gap 0.15 | 90 ohm pair, gap 0.20 | 120 ohm pair, gap 0.20 |
|---|---|---|---|---|
| 7628 | 0.35 | 0.25 | 0.29 | 0.13 |
| 3313 | 0.15 | 0.14 | 0.16 | 0.07 (too thin) |

A first run on a coarser grid gave widths 10 to 29 % larger; the table is the finer run. Without solder mask the
finer run agrees with Hammerstad's closed formula for single lines within 1.2 to 2.6 % (`calc/bare.py`); for pairs
there was no such check. Mask lowers a single line by 1.9 to 3.3 ohm. JLCPCB's own example
(https://jlcpcb.com/blog/usb3-differential-signaling-design-guide) says 0.33 mm with a gap of 0.31 mm gives
90 ohm and 50.47 ohm single; mine gives 91.7 and 51.2 ohm on 7628, but I did not see for which height their
example holds. No published widths of their calculator for these stack-ups were found.
Tolerance: 10 % on the capability page, 20 % on
https://jlcpcb.com/help/article/multi-layer-pcb-standard-laminated-structures : contradiction, ask them.
CAN and RS-485: 120 ohm is the cable. On the board short stubs count: round trip below a tenth of the rise
time (https://www.ti.com/document-viewer/lit/html/SLLA272D/GUID-D689C67D-ED23-477F-BC1E-F680139458AB). So
120 ohm needs no stack-up of its own.

Assembly: https://jlcpcb.com/capabilities/pcb-assembly-capabilities

| | Economic | Standard |
|---|---|---|
| Sides | one | both |
| Layers | 2, 4, 6, standard stack-up only | 1-32 |
| Pieces | 2-50 (6 layers 2-30, green, 1.6 mm, ENIG) | any |
| Smallest part / pitch / BGA | 0402 / 0.4 / 0.5 mm | 01005 / 0.35 / 0.3 mm |
| Board | no half holes | at least 70 x 70 mm, rails and fiducials |

(Which layer count belongs to which row is inferred from the order of their table.)

Prices without parts and shipping:

| | 5 pieces | 30 pieces | 100 pieces |
|---|---|---|---|
| 2 layers, 100 x 100 mm, lead-free tin (docs/FAB.md, 2026-12-23) | 3.30 | 35.40 | 95.40 |
| 4 layers | from 7, 100 x 100 mm (https://jlcpcb.com/features/prototype-pcb-way) | not found | 106.30 in March 2024 (https://jlcpcb.com/blog/special-discount-on-quality-4-layers-pcbs) |
| 6 layers | from 35, coupons bring it to 2 for 50 x 50 mm | not found | 670-950 for 100 x 80 mm, a competitor's estimate (https://atlaspcb.com/blog/jlcpcb-vs-custom-pcb-manufacturer-production-volume-cost-2026) |

Prices move: rise on June 26 (https://jlcpcb.com/news/jlcpcb-pcb-pricing-notice), surcharges for volume
dropped on August 3 for 1, 2 and 4 layers (https://jlcpcb.com/news/jlcpcb-fr4-pcb-price-adjustment-august2026),
filled vias on 4 layers dearer and 6+ layers 5 days slower for some weeks from August
(https://jlcpcb.com/news/pcb-lead-time-and-price-adjustment-august2026).

## 3. Power electronics and antennas

What layout has to know: amperes per net (phases, shunts, supply), volts per net, which pins form the hot
loop (upper switch, lower switch, capacitor), which pins are sense taps, which pads are thermal.

| Question | Method | Fact |
|---|---|---|
| Voltage drop, current density | existing solver, N sheets, all nets with amperes | |
| Vias | table per hole | TI: 0.55 A (8 mil), 0.81 (10), 0.84 (12), 1.1 (16) |
| Heat | existing solver, N sheets, via barrels | R = L/(k A); 1 cm square of 1 oz: 71.4 K/W, 2 oz 35.7; vias in thermal pads without spokes |
| Losses | formulas: I^2 R(T), V I (tr + tf) f / 2, Qg Vg f, dead time | 20 A in 1 mohm = 400 mW |
| Hot loop | L = mu0 h l / w over a plane, else outline of the loop | 10 x 5 mm: 0.53 nH at 0.21 mm, 4 nH on 2 layers (my arithmetic) |
| Snubber, ringing | f = 1/(2 pi sqrt(L C)), R = sqrt(L/C), C = 3-4 times the switch's | textbook rule, no source looked up |
| Shunt (Kelvin) | from the solved field: volts between the taps against I R; limit 1 % | |
| Creepage | per pair of nets by volts | 31-100 V: 0.65 mm bare, 0.3 mm under mask |

Sources: TI SLVA959B https://www.ti.com/lit/pdf/slva959 (vias, heat, gate tracks from 20 mil, taps as a tight
pair); hot loop with the return on the first inner layer: EPC,
https://we-online.com/files/pdf1/epc_wurth-day_boston_part1_layout_2024-10-22-boston-2024.pdf .
Creepage: an open program's table has 0.64 mm bare and 0.30 mm coated for 31-100 V
(https://docs.rs/crate/pcb-toolkit/latest/source/src/spacing.rs), JLCPCB's blog 0.15 and 0.10 mm for 51-100 V
(https://jlcpcb.com/blog/pcb-voltage-clearance-guide). They disagree; the larger values cost little.

Referees: own finite-element script (exists), scikit-fem (BSD-3, https://github.com/kinnala/scikit-fem), Elmer
(GPL-2/LGPL-2.1, https://github.com/ElmerCSC/elmerfem), openEMS (GPL-3, for pairs and loops), NEC2 (used
already). OpenFOAM: not needed; no airflow in 30 hours.

ESP32-C3 (https://docs.espressif.com/projects/esp-hardware-design-guidelines/en/latest/esp32c3/pcb-layout-design.html):

- Four layers recommended: parts and signals, whole ground, supply with few signals, few signals. Two layers
  are possible with whole ground below.
- 3.3 V track at least 25 mil, to VDD3P3 20 mil, others 10; nine or more vias in the exposed pad.
- Crystal 2 mm away, no vias in its tracks. RF track 50 ohm, outside, no vias, matching parts at the pin.
- Module: antenna outside the base board or the board cut away below it; 15 mm free in all directions in a
  housing. For our rectangle: module at the edge, antenna overhanging. Checks: no copper, screw, battery or
  motor inside the box; a warning is a warning, never a promise of range.
- USB: 90 ohm pair, short, equal, few vias.

## 4. Mechanics

Today `crates/nihilo-mech/src/solid.rs` stacks slabs along z with exact arcs (`crates/nihilo-geom/src/exact.rs`)
and writes STEP and STL. That covers cases, plates, brackets cut from sheet and gear blanks. Missing: cuts from
a second side, fillets, bends, assemblies with joints.

| Maker | Takes | Limits that become checks | Price from |
|---|---|---|---|
| JLCCNC https://jlccnc.com/help/article/cnc-machining-ordering-guidelines , https://jlccnc.com/help/article/CNC-Machining-Design-Guideline | only STEP, with a drawing for threads and tolerances | inner radius depth/10 + 0.5 mm; walls 0.8 metal, 1.5 plastic; 0.1 usual, 0.05 best; thread up to 3 D; 1100 x 600 x 500 | $5 |
| JLCCNC sheet metal https://jlccnc.com/blog/sheet-metal-design | STEP (https://jlccnc.com/) | bend radius 1 t, hole 1 t, hole to edge 1.5 t, to bend 2 t, flange 3 t (PCBWay 4 t: https://www.pcbway.com/rapid-prototyping/Sheet-metal/bending.html) | $0.40 |
| JLC3DP https://jlc3dp.com/help/article/3D-Printing-Design-Guideline | STL, STEP, OBJ, 3MF for colour (https://jlc3dp.com/3d-printing-quote, from a search summary) | walls for a part of 100 mm: resin 1.5, nylon 2.0, metal 2.0, FDM 2.0; 0.2-0.3 mm or 0.3-0.4 %; holes 0.3-0.5; fit 0.2-0.4 fixed, 0.5-0.6 moving; printed thread M6 up | $0.30 resin, $1 nylon, $8 metal |
| PCBWay CNC https://www.pcbway.com/rapid-prototyping/CNC-machining/ | no STL | | |

| Kernel | Licence | Verdict |
|---|---|---|
| arris 0.15.0 (2026-12-22) https://github.com/arris-labs/arris | MIT/Apache-2.0, Rust without unsafe | try it: booleans, fillets, shells, STEP both ways, deterministic, says which face came from where. Risk: first release 2026-09-05, new interface every one or two weeks, by its own count 2,729 of 10,752 nearly touching booleans fail |
| truck; fork monstertruck 0.4.3 https://docs.rs/monstertruck | Apache-2.0 | second choice; truck's last release 2024-09 |
| fornjot https://github.com/hannobraun/fornjot | | ended |
| csgrs, manifold https://github.com/elalish/manifold | MIT; Apache-2.0, C++ | meshes only: collision and pictures, no order for metal |
| Open CASCADE | LGPL, C++ | outside judge of our STEP files, not in the product |
| SDF | | no exact faces, no useful STEP: no |

Trial for arris, two hours, go or stop: bracket with four holes and fillets, arm link with a bearing seat from a
second side, motor flange. Pass: all volumes against closed formulas to 1e-6, STEP opens in Open CASCADE as one
valid solid with the same volume, two runs give the same bytes.

Language for agents: P3D-Bench (https://arxiv.org/html/2606.11152v2) finds OpenSCAD the strongest format, CadQuery
often invalid; failures are wrong parameters (54-55 %), kernel errors (24-27 %), undefined references (16 %). So:
declarative, no picking of faces by number, every feature named, errors that name the feature, interfaces
(bearing 6811, servo flange, M3 insert) from packages with sources. KCL's interpreter is MIT but its geometry runs
at the vendor (https://github.com/KittyCAD/modeling-app); build123d and CadQuery are Apache-2.0 with Open CASCADE.

Strength: beams, bolts, bearing seats and teeth by closed formulas with a safety factor; a small linear
finite-element solver on tetrahedra is a later step. Referees: CalculiX (GPL-2 or later, http://www.calculix.de/),
scikit-fem.

Reference designs to aim at: Berkeley Humanoid Lite (printed cycloidal gears, desktop printers, under $5,000,
https://arxiv.org/html/2504.17249v1); SOMA, a desk arm with printed 40:1 cycloidal joints
(https://www.pcbway.com/project/sponsor/SOMA_a_desk_robot_arm_with_printed_cycloidal_joints_88f01946.html).

## 6. Not verified

- Quotes for 30 and 100 pieces with 4 and 6 layers (the quote page needs a browser).
- My widths against JLCPCB's calculator; the impedance tolerance (10 or 20 %).
- IPC-2221 itself (paid); the two public tables disagree.
- Which stack-up an Economic order with 4 layers gets by default.
- arris: neither compiled nor tried. Licence of FastHenry2. Contents of two escape papers beyond the abstract.
- Whether our placer and router manage 200 tangled parts, and how long they take.
- Pairs in the table of widths rest on my calculation alone.
