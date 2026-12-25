# Heat, copper, edges, emissions

What `nihilo-physics` computes about a finished board, by which equations, and how far the
results can be trusted. Everything is steady, what lasts and not what happens in the first second,
except "Pulses".
Nothing here is a full field solver. Where a model is coarse it errs to the side that warns too
early, and the direction is stated.

Lengths in formulas are metres, temperatures kelvin, unless a unit is given.

## Heat

### What is solved

The board is a plate of laminate with a layer of copper on either side, and with two or four more
inside. Heat enters at the pads of the parts, spreads through copper and laminate, passes from
layer to layer through laminate and plated holes, and leaves through the surfaces.

- **Laminate**: the outline of the board with its round corners, without the holes that are not
  plated, as thick as the board. Conducts 0.81 W/mK along the board and 0.29 W/mK across it [1].
- **Copper**: pads, tracks, vias and areas of all nets, joined where they touch, `copper` thick
  outside and 15.2 um inside, at the depths that "Voltage lost in copper" states, 385 W/mK. A pad
  with a hole is copper all over; the hole is filled anyway.
- **Plated holes** join the copper of all layers: a tube of copper 18 um thick [2] outside the
  finished drill, from each layer to the next. The hole of a pad for a lead is filled with
  solder, 50 W/mK; a via is hollow.
- **Parts**: the watts of a part enter its inside, the junction. From there a resistance `R`
  leads to the copper under its pads, spread over them by area: a square metre of pad takes its
  share of `1/R` and sees the temperature of the copper below it. So

      junction = mean over the pads of the board's temperature + watts x R

- **Raised parts**: a body at least 0.5 mm above the board, a display module or one on a socket,
  is a node of its own. Leads of brass, 110 W/mK, join it with its pads: as long as
  the gap, each half as large in section as width times height of its drill; where there are none,
  the `R` of below. Its top and sides
  give heat to the air. Below it the board does not see the air but a gap, and across it the
  body.
- A part without a pad gives its heat to the air alone.
- **Heat that grows**: the simulator has its models at 25 C. All heat of a coil grows with the
  resistance of copper, and that of a transistor with `T^1.5` as under "Losses", as far as its
  current makes it in the resistance of its channel: mean times largest current, the only two that
  a run keeps, times the resistance at the gate voltage of the run, but no more than all its heat.
  The product is no less than the mean square, so this errs to the warm side. Heat of a
  transistor that is not driven to the end stays, and that at its edges. A chip that switches a load through transistors
  of its own, up to 2 ohm each and without a linear regulator beside them, tells only the current of its supply: the
  square of the largest counts, which mostly makes all of its heat grow. DRV8871 draws 1.55 times at 125 C. The report states the
  watts at the temperature found. Growth ends at 1083 C, where copper melts: a transistor that runs
  away gets a temperature that no part has.
- **Currents** warm the copper that they pass: `t E^2` of the field that "Voltage lost in copper"
  solves, place by place, and that of the barrels, half of it in each of the two layers. Every net
  counts with the scenario in which it carries most, and grows with the temperature that the copper
  gets, 0.39 % per kelvin of its resistance at 20 C. A net that would not warm the thinnest track by
  10 K is left out.
- **Heat sinks** have one temperature. What of the board lies under one gives its heat to it through
  the stated resistance of the pad, each square millimetre its share, and none to the air; the sink
  gives it to the room through its own, also out of an enclosure. Solder mask, some 0.1 K/W on 9 cm2,
  is left out, and a pad that does not reach everywhere. `P010` tells of parts in the way.

### From junction to board

A package may state `theta-jb`, from the chip to the copper below its pads: that is `R`. Every part
with a die pad should. All of its heat then goes through the pads at least half as large as the
largest one: the number is measured at the die pad, and the leads hang on wires.

Datasheets of small packages state `theta-ja`, junction to air, measured on some board, and it
contains that board. Where both numbers are published, the part between the chip and the pads or
leads makes up

| part | junction to air | to lead, board or case | share |
|---|---|---|---|
| AO3400A, SOT-23, on a square inch of 2 oz copper, typical [3] | 100 | 63 | 0.63 |
| the same, largest | 125 | 80 | 0.64 |
| AP2112K, SOT-25, no heatsink [4] | 184 | 96 | 0.52 |
| SMF5.0A, SOD-123FL [5] | 220 | 100 | 0.45 |
| SHT40, DFN-4 [6] | 297 | 193 | 0.65 |

Packages with a tab or an exposed pad lie far lower, at 0.2 to 0.3. We take `R = 0.6 theta-ja`
for all that state nothing better: right for small packages, far too hot for those with a tab. For
parts that state neither, `R` falls with the size of the body, `A` in mm2:

- resistors, capacitors, inductors: `68 / sqrt(A)` K/W. Vishay [7] measured 90, 63, 38 and
  32 K/W between film and solder joint of 0402, 0603, 0805 and 1206; the formula gives 96, 60,
  43 and 30.
- anything else: `340 / sqrt(A)` K/W, a moulded package without a die pad.

### Air

- **In the open** the board lies flat with nothing near it. Every point of its surface, the
  narrow sides included, loses `h (T - room)`, with `h` taken at the temperature right there:

      h = h_convection + 0.9 sigma (T^2 + room^2)(T + room)
      h_convection = k / L (S + F G Ra^(1/4)),    L = sqrt(surface of the board)

  This is the correlation of Culham, Yovanovich and Lee for cuboids [8] with
  `S = (3.192 + 1.868 x^0.76) / sqrt(1 + 1.189 x)`, `x = height / sqrt(width depth)`,
  `F = 0.670 / (1 + (0.5/Pr)^(9/16))^(4/9)`, `G = 2^(1/8) (height (width + depth)^2 / (width
  depth + height (width + depth))^1.5)^(1/4)`, all for the board lying down, height being its
  thickness. Air at the mean temperature `T_f` of surface and room, in kelvin:
  `k = 0.0263 (T_f/300)^0.86`, `nu = 1.589e-5 (T_f/300)^1.77`, `alpha = 2.25e-5 (T_f/300)^1.85`,
  `Pr = 0.71`, `Ra = 9.81 (T - room) L^3 / (T_f nu alpha)`.
- **Raised bodies** use the same law with their own size.
- **A gap** of thickness `s` passes `k/s` and more once warm air below begins to turn over [9]:
  `Nu = 1 + 1.44 [1 - 1708/Ra]+ + [(Ra/5830)^(1/3) - 1]+` with `s` as the length in `Ra`, and
  only when the lower side is the warmer one. Radiation across it: `sigma/(2/0.9 - 1)` in place
  of `0.9 sigma`.

### In an enclosure

Air and walls are three nodes: the air inside, the inner face of lid and sides, their outer
face.

- The device stands on something: its floor passes no heat, and neither does the solder side of
  the board, which faces it.
- The air between board and lid is one layer as in "a gap", `s` being the height from the board
  to the lid, with the mean temperature of the board's upper laminate below and the inner wall
  above. Every surface in there passes twice the coefficient of that layer to the node of the
  air: the upper side of the board, raised bodies, and the inside of the lid and of the sides
  down to the board.
- Surfaces of the board and of raised bodies also radiate to the inner wall, as across a gap.
- The narrow side of the board sees the wall across `gap`.
- The walls conduct over the outside of lid and all four sides, through `wall`: PLA 0.13, ABS
  and ASA 0.17, PETG 0.20 W/mK.
- Outside, lid and sides lose heat to the room by the law for a cuboid with the outer size, at
  one temperature.

### How it is solved

Square cells of 1 mm in the report, computed on cells of half that size, with three layers of
laminate at 1.6 mm (two to eight, about 0.52 mm each) and nodes on their faces. With copper
inside, each stretch between two foils has as many of its own, one at least, and copper there
passes heat to the laminate on both of its faces, each as below. Boards over 150
cm2 get larger cells, so that a side has no more than 60 000 of them. A cell may hold several
pieces of copper that do not touch, cut along its lines exactly: between two cells a piece
conducts by the length on which it crosses the line, so a straight track of any width and
direction has its exact resistance.

Copper in the middle of an area is as warm as the laminate below. At its rim heat crowds within
less than a cell, so there a resistance joins the two that gives the field further away its
exact size. Let `c` be the side of a cell, `s` the thickness of a layer, `a` the area and `r`
the rim of a piece of copper within a cell.

- **The edge of an area**, a piece that touches one without a rim. On this grid a half-plane of
  copper without such a resistance acts as if it ended `1/4 + q/(2 (1 - q))` cells beyond its
  last node, with `q + 1/q = 2 + 4/g`, `g = (0.81/0.29)(s/c)^2`: the solution of Wiener and Hopf
  for the equations of the grid. `g = 3` makes that half a cell, so that copper which covers
  whole cells ends where it should; this is why layers have the thickness they have. A piece
  that covers part of its cell conducts, in W/K,

      0.81 s/(2 sqrt q) x b/(1 - b),   x = r/c,   b = a/c^2 + x (1/4 - q/(2 (1 - q)))

  which moves the end to its place; from `b = 1` on the joint is as good as perfect.
- **Narrow copper.** A strip of width `w` on a half-space is as good as a wire of radius `w/4`,
  a node of a grid as good as one of 0.14 times the diagonal of its mesh [18], lengths across
  the board stretched by `sqrt(0.81/0.29)`; let this diagonal be `m`. What lies between the two
  radii joins copper and laminate:

      pi sqrt(0.81 x 0.29) (r/2) / ln(0.56 m c/a)

The coefficients of the surfaces are adapted to the temperatures until less than 1e-4 of the
heat goes astray. `imbalance` is the share of the heat that the room does not receive.

The report shows the warmer side of every cell, and the temperature of the air where there is no
board.

### Errors

- **The method** is good to 4 % of a rise. Finite elements (below) agree with it on 46 random
  boards of 11 to 18 by 9 to 14 mm, a third of them in an enclosure: the rise of parts is 0.7 %
  too small on average and never more than 3.3 % off, cells of the map miss by up to 3.2 % of
  the largest rise. Cells of half the size change the rises on 48 such boards and on the sample
  by 1.6 % at most. The smaller the only copper is, the more is missing. Compared once with a
  series solution, a pad alone on a bare board came out up to 2.4 % too cool with a side of 1 mm
  or more, up to 5.3 % with 0.6 mm. With four layers the rise of parts on 18 boards is
  0.8 % too small on average and never more than 2.8 % off, and cells of half the size change it
  by up to 2.6 %. A strip right above a plane inside
  passes 5 to 12 % more heat down to it than the exact field if it is 0.2 to 0.6 mm wide, and
  1 % less from 1 mm on: such a track comes out by as much too cool, compared with the plane.
- **The numbers that go in** weigh more: conductivity of the laminate, thickness of the foil,
  how the air moves. Against measurements of others (below) rises of parts come out between 20 % too
  small and 22 % too large, on 19 boards of one maker with every dimension stated 6 % too large on
  average. A rise is therefore trusted to a quarter: a part that would break its limit with
  25 % more gets a warning. That is not so for every board: a SOT-223 on one of 4.5 x 5 inches
  comes out 17 and 55 % too warm on average of two published series, for which we have no explanation.
- **Junctions** are as good as `R`: without `theta-jb` too hot for packages with a tab or an exposed
  pad, where `R` is at least two to three times too large. For the five small ones above it lies between 8 % too small
  and 33 % too large.
- **In an enclosure** the heat that parts lose below the board is not counted, nor what flows
  out through the floor and the wires: too hot. A slotted or open case is not modelled; it runs
  cooler than the closed one.

### Left out

Solder mask and silkscreen, heat that leaves through cables, screws and the floor, the breeze of
a fan, the sun, neighbours of the device; heat that runs directly from the body of a part into
the air or, under it, into the board. All but the sun and the neighbours make
the result too hot.

In a scenario of less than a second something that happens once would look like a load: the capacitors behind the
switch at the inlet take 0.09 J when the supply comes, which is 0.9 W on the average of 0.1 s. There the average of
its second half counts, or all its heat spread over a whole second if that is more.

The watts are averages over a scenario: a load that is on for a tenth of it counts with a tenth
of its heat, which is too cool for a device that may stay on. So the same is solved once more
with every part and the copper of every net as hot as in its worst second, as if that went on for
good (`lasting`). What
breaks a limit only there is a warning: nobody can tell from a run whether it lasts. A scenario
in which it does turns the warning into an error. A load that is on for less than two seconds may
be cut in two by the seconds, which are counted from the start of the scenario, and then counts
with a part of its power.

### While a load lasts

How soon is it too hot? From the temperatures at rest under the average, the same network goes on in
time under the heat of the worst second (`endurance`, `heat_after`): laminate with 1.9 MJ/m3K, an
estimate good to some 15 %, and copper with 3.45 MJ/m3K store heat, each where it lies. Bodies of
parts, heat sinks and the enclosure store none, because no package states what they weigh: whatever
is large warms later than said, never sooner. Steps by the method of Alexander (SDIRK2), each 1.25
times longer than the last one, up to a day. P001 says the seconds, for what would get too hot. `fab` and
`view` print the hottest part ten minutes after the busiest second began to last, and for good, where
that is at least 1 K more than under the average. To ask what a motor's 10 A do in ten minutes, write a scenario
that draws them for two seconds: in one that is shorter than a second the time before counts, too.

A strip heated at its end agrees with the series of cosines along it and across the laminate within
1 % from three seconds on and within 6 % after one second, when the few slices of laminate are too
coarse. AO3400A on its square inch of copper [3] is stated with 70 K/W for ten seconds and 100 at
rest; computed 76 and 118.

## Voltage lost in copper

### What is solved

For each supply net and for ground: the potential `V` in its copper in every layer, where
`div(t grad V) = 0` apart from the contacts, with

- the resistivity of annealed copper, `1.724e-8 (1 + 3.93e-3 (T - 20 C))` ohm metres [10], at
  the highest temperature of the room that the design states;
- pads of pins that carry a current and rims of plated holes as contacts of one potential each:
  the pad with its solder on it, the hole with the outside of its plating;
- holes as resistances `rho length / (pi (drill + 18 um) 18 um)` from each layer to the next; where
  the net has no copper around the hole, the current passes through;
- foil `copper` thick outside, and inside as thick as the build has it, 15.2 um [27]. Layers are
  apart by the laminate between them, 0.2104 mm for the outer ones of the usual build with four;
  foils themselves count as thin here. Two layers are apart by the thickness of the board;
- pins that take a current out of the net at their pads. The pins that feed it are held at one
  voltage.

`worst_volts` is the highest voltage at a feeding pin less that at the pin that gets the least.
A pin that no copper connects with a source loses the whole supply. Pins feed a net when their
current is negative; if there is none, the output of a regulator does, or the connector by which
power comes in, or else the strongest of the transistors, diodes, resistors and inductors that
lead to a net which is no supply by name.

A switch, a fuse or a coil between two supplies of the same voltage passes its current on to the
one that nothing else feeds. What a part of the `harness` takes, a motor or a strip of lamps,
leaves the board through the contact that the source plugs it into (`lamp.PLUS -- out.P1`), and
comes back the same way. If the source names only the net and two connectors are on it, nobody
knows which one: half is `assumed` for each.

What a transistor switches or what lies behind a fuse is no supply by name either, and the router
lays it as thin as a signal. Such nets are solved for the heat of their copper (P003), and so
are supplies of which nobody can tell what feeds them; volts lost there are not judged. The pin
that is known to carry most, by the first element of its part or by its supply current, feeds
the others (`paths`). What none of the others is known to take goes to the pins of which nothing
is known, those of a connector for instance. If there is one of these, that is certain, and no
less than what is said. If there are several, it is `assumed` to divide equally, and P003 is a
warning at most. Inputs, outputs of the processor, gates and capacitors count as nothing beside
what carries much. A signal that carries too little to warm the thinnest track by 10 K is left out.

The currents are averages over one scenario, or over one of its busy seconds: those in which a
part, or all together, took clearly more than on average. They are what flowed at one time, so
parts that take turns are not added up. Volts are lost at once, and a second with too few of
them is an error like a whole scenario. The currents add up to zero in every net: what the parts
take comes out of the regulator or the connector that feeds them. If more was measured to come, through a shunt or
a switch, and something hangs on a cable whose current nobody measured, such as a servo with a model in C, the
rest leaves there: by the contact that the source names, or by those of all connectors on the net, `assumed` to divide equally. Of all these each net is
reported with the one in which it loses most. The pin that keeps least above its `operating`
minimum, `tightest`, need not be the one that loses most, and the copper gets warmest perhaps in
yet another scenario, with `dense_amps` in the net: both are looked for in all of them.

Copper does not get warm at once. The heat of 3 A in a track of 0.2 mm, spreading as from a line
into laminate (0.4 W/mK, 1.9 MJ/m3K), warms it by some 45 K in the first second, a small part of
what they do for good. So `amps_per_mm` is that of
whole scenarios, and the densest copper of a busy second is told apart, as `second_per_mm` and
`second_amps`, where it gets warmer: more than 30 K there are a warning.

`amps_per_mm` is the largest current per width of copper, averaged over squares of 0.5 mm, at
least 1 mm away from the pads and 0.5 mm from the holes at which currents enter: right at a pad
the current has not spread yet, and the pad itself takes care of its heat. A net without such a
place reports the largest one beside its contacts.

`via` is the hole without a lead that gets warmest, with the amperes in the one stretch of it that
carries most, and `second_via` the same for a busy second where that is more. Every hole is solved
for by itself: of a row across a corner the first one carries more than its share.

Cells of 0.2 mm, cut as above, no more than 200 000 per layer.

### Errors

- **The method** is good to 3 % of a drop. A straight strip has its resistance within 0.5 %,
  whatever its width and angle; half a ring within 0.1 %. A contact smaller than two cells adds
  an error of its own, 3.3 % between two round lands of 0.34 mm, 0.6 % from 0.6 mm on. On the 46
  random boards the worst drop is 0.4 % too large on average, between 0.6 % too small and 2.3 %
  too large; on 18 boards of four layers it is at most 2.8 % off. Cells of half the size change drops by 2.3 % at most and bring all of them within
  0.8 % of the finite elements, for five times the time.
- **The numbers that go in** make the true loss 10 to 20 % larger than the computed one, see
  "left out". The limits of P002 leave room for that. On lone narrow tracks it can be the other way
  round: ordered with 35 um, they were found with 62, plated so much thicker [38], and lose 45 % less.
  So a track is no shunt and no fuse.
- `amps_per_mm` is a mean over half a millimetre. Right at an inner corner the current is
  denser, on a spot too small to get warm by itself.

### Left out

Resistance of solder and pins, foil that is thinner than ordered or less pure than annealed
copper, and copper that is warmer than the room, 0.4 % per kelvin. All of them make the true
loss larger than the computed one.

What pulses do to copper: it is warmed by the square of a current, but here counts the average of
its magnitude. A motor that a transistor feeds a quarter of the time warms its tracks like twice
the average that is reported.

The transistors of a leg of a bridge take turns, and a winding keeps its current meanwhile: the
contact between them carries what both carry. Until 24 December 2026 it was the larger one alone.

What is on for less than a second counts with its average over that second: while it is on,
copper loses more than reported.

## Measured currents

A resistor of 0.1 ohm or less, with an analog input of another part on both of its nets, or on one
and that part's ground on the other, measures a current. The input may sit behind a resistor of
its own; what counts is where that hangs on the net. For each such pair of taps the potential of
both nets is solved as above, with one difference: the current enters and leaves the shunt only
where its body covers its pads. The rest of a pad is copper like a track, for there half a
milliohm for each square is no longer nothing.

`extra_volts` is what lies between resistor and taps on both sides together, each side with the
scenario or busy second in which it is most; other currents in the same copper, those of the
neighbouring phases in ground for example, are in it. `P008` compares it with `amps x ohms` in the
scenario or second in which the shunt carries most. Against a strip whose squares can be counted
it is 0.09 mV too low at 10 A, whatever the distance (3 % at 1 mm, 0.5 % at 5 mm), because the tap has a
width.

Left out: the solder on the free part of the pads, which makes the true mistake a third smaller
at most; the inductance of shunt and loop; the resistor's own tolerance. A current that changes
its direction, as in the phase of a motor, has an average of nothing, and a shunt of which the
runs know no average is not judged.

## Pulses

### What is solved

How warm copper gets while a current lasts that is not there for good: `pulse::Strip` for a
stalled motor, or for a short circuit until something ends it. The copper is long against its
width `w` and of one temperature across it; its resistivity follows that temperature, its heat
capacity is 3.45 MJ/m3K. If it gave nothing away, `J` amperes per square metre would take

    t = 3.45e6 / (1.724e-8 x 3.93e-3 J^2) ln(r(T) / r(T0)),   r(T) = 1 + 3.93e-3 (T - 20 C)

which is the law of Onderdonk (`alone_seconds`). On a board it warms the laminate, 1.9 MJ/m3K,
through slices ever farther away. Lengths along the board are divided by `sqrt(0.81/0.29)`, so
that laminate conducts 0.29 W/mK in all directions; at the distance `z` heat then passes through
`pi (w/4 + z)` metres per metre of copper: a wire as good as a strip [18] from far away, and
nearly the strip itself close by. Beyond the thickness of the board it runs along it to both
sides. Implicit steps, each made once whole and once in halves.

### Errors

The rise is 1 to 16 % too large, against finite elements in the cross-section (below): most for
copper some millimetres wide after a tenth of a second to a second, least for narrow tracks and after
ten seconds. The heat capacity of the laminate is an estimate, 15 % of it are 8 % of a rise.

### Left out

What the air and the copper on the other side or beside it take: too warm after some ten
seconds. Heat that melting takes; at 1085 C the computation ends, and long before that a real track
has lost its board: P003 ends at 300 C, see below. Bond wires and what happens within a transistor:
packages do not say what they stand.

## Tracks and vias by themselves

What P003 judges by, and what `demands` asks for before there is a layout (`crate::rest`).

**A track** (`Strip::rise`), long against its width `w`, on a board of the thickness `t` with no other
copper. Its heat passes the laminate below it as in "Pulses", and spreads along the board to both
sides, whose faces give it to still air and by radiation, `h` for both together:

    rise = q (R + 1 / (h w + 2 sqrt(h 0.81 t))),   R = ln(1 + 4 t / (w s)) s / (0.29 pi),   s = sqrt(0.29/0.81)

`q` are the watts per metre at the temperature found. `h` is that of a level board of 100 x 100 mm at
the temperature that its laminate has beside the track, by the same laws as in "Temperatures". Layers
inside count the same: IPC-2152 [21] has one chart for both.

**A via** (`rest::Barrel`) is a short wall of copper, 18 um thick, cooled at both ends: its middle is
`P L / (8 k A)` warmer than those, and each half of its heat `P` spreads in the layer that it meets, as
from a point into a sheet until the board has given it away. That comes on top of what the tracks do.

Against the measurements in the table below tracks come out 20 % too cool to 35 % too warm, too cool
only where they are 5 mm wide and get less than 20 K warm. Between 10 and 30 K the chart of IPC-2152
is met to +7 and -16 % from 0.25 to 5 mm. The old formula of IPC-2221, by which this was judged
before, had a quarter of what was measured on a track of 5 mm, and as for vias, 700 K where 4 K were
measured. Planes and wide copper beside a track cool it, which is not counted.

## Losses

### What is computed

What the two transistors of a leg between a supply `V` and ground turn into heat while they
switch a current `I` that a coil keeps constant (`losses::Leg`). For power stages whose edges a
simulation has averaged away, or before there is a simulation. The transistors are those of the
simulator, with the parameters of their `model`: `vto`, `kp`, `lambda`, `rds`, `cgs`, `cgd`, `cds`
and those of the body diode.

- **Conduction**: `I` times the voltage at which the model carries `I`, for the share of the
  period in which it does. `kp` and `rds` change with the absolute temperature, `R ~ T^1.5`. The
  exponent is an estimate for all of them; AO3400A [3] states 1.56 times from 25 to 125 C and
  this gives 1.54.
- **Edges**: the voltages of gate and drain are followed step by step (SDIRK of second order)
  through

      Cgs vg' + Cgd (vg' - vd') = (Vdrive - vg) / Rgate
      (Cds + Cother) vd' + Cgd (vd' - vg') = I - channel(vg, vd) - diode(vd)

  `Cother` being the drain of the other transistor, `cds + cgd`. The heat is the integral of
  `channel x vd` beyond what conduction would have been anyway. The charge of both drains is in
  it.
- **Dead time**: `I Vf` in the body diode of the transistor that takes over, twice per period.
  If the current is too small to bring the middle to the other side in that time, this
  transistor turns on against the rest `Vr` of the voltage and loses `(Coss + Coss) Vr^2 / 2`.
- **Recovery** of that diode: its charge times `V`, all of it in the transistor that forces it
  off, which is more than the truth. The simulator's diode has none, so the caller has to give
  it; without it nothing is counted.
- **Gate**: `(Cgs Vg + Cgd (Vg + V)) Vg` per period. It warms driver and resistors, and is told
  apart.
- **A phase of a motor** (`Leg::phase`): all of this for 48 places on a turn of the field.

`copper_watts`, `cable_ohms`, `ripple` and `with_ripple` do the same for coils, contacts and
cables, `I^2 R` at their temperature. Losses in cores are not in it; no package states them.

### Errors

The computation agrees with ngspice on the same equations within 0.4 % of an edge. Those have
constant capacitances, while a real drain has several times its nominal one below a few volts:
what is fitted to the gate charge at half the rating is good for that voltage. Without the
inductance in the source of the package, which slows large currents down, edges come out too
quick; without that of the loop, turning off has no overshoot and turning on no relief.
Thresholds do not move with the temperature.

## Motors

`nihilo_physics::motor` takes a motor as two bodies, its winding and its housing, with the four
numbers that datasheets state: `R1` from winding to housing, `R2` from housing to air, and the time
constants of both, which give their heat capacities `C1 = t1/R1` and `C2 = t2/R2`:

    C1 dTw/dt = P20 (1 + 3.93e-3 (Tw - 20 C)) - (Tw - Th)/R1
    C2 dTh/dt = (Tw - Th)/R1 - (Th - Tair)/R2 + Pother

`P20 = 3/2 I^2 R` for three phases, `R` between two terminals at 20 C and `I` effective in each wire,
in star and in triangle. The equations are linear, so rest and every later moment have exact
solutions. Where `P20 x 3.93e-3` exceeds what cools the winding it runs away, at a stall within
seconds. `Pother` is heat of iron, bearings and of a board fixed to the housing; the board in turn
sees the housing as a `heatsink` with `R2` to the air and the motor's heat behind `with`.

- ngspice finds the same as `after` within 0.05 K for a load, for cooling down, and for a stall of 8 s.
- Four windings of one motor, maxon EC 45 flat with 50 W [34], shall get to 125 C with their nominal
  currents. With the four numbers of its catalogue the two fast ones get to 122 C, those with
  3480 and 2360 rpm only to 107 and 92 C: 0.82 and 0.67 of the rise. The catalogue has one set of
  numbers for all speeds. **For a motor that turns slowly take half as much rise again.**
- Magnets that weaken when they are warm, currents that crowd in thick wire, and a housing that is
  not equally warm all over are left out. No package states these numbers yet and no command
  prints the result.

## The hot loop

When a transistor of a power stage turns off, its current moves to the other switch within
nanoseconds. The way round through both switches and the capacitors beside them has to follow, and
its inductance answers with a voltage that comes on top of the supply.

### What is solved

A stage is two switches in series from a net with a voltage to ground, or to a shunt of 0.1 ohm at
most that leads there: transistors, or one of them and a diode. Each is paired with the nearest
partner. The capacitors are all between the same supply and ground that are no more than some 10 mm
farther than the nearest one. A stage is passed over if a current that stops at once in the longest
possible loop of its size, 1.5 nH for each millimetre around it, could not bring a transistor to its
limit: what drives a buzzer or a relay.

- **Inductance.** Within nanoseconds a current takes the way of the least magnetic energy, whatever
  its resistance. All copper within 3 mm of the parts, in every layer and of every net, is cut into
  square cells; what flows from cell to cell is a flat tape, a via a tube. The flux that two tapes
  share is known in closed form [29]. Of all currents that go round once and add up to zero in
  every cell the one with the least energy is found; mirror currents in planes come with it.
  800 cells in all layers together, on four grids shifted by parts of a cell, and the mean of them.
- **Parts.** Inside a part the current runs in a sheet as large as body and pads, at half of the
  height of the body. That is an estimate. `least_volts` is computed with every part as flat as
  copper.
- **Voltage.** The coil keeps pushing the current `amps`, the largest of any run over 1 us. Gate,
  channel and capacitances follow the equations of the simulator, step by step, from a gate that is
  on to the first swing after the channel has shut; the current goes on through the inductance and
  the diode of the other switch. The gate is pulled to its source through the resistor before it and
  the resistance that the driver states. A driver that states none counts as perfect if there is a
  resistor. If there is neither, the inductance is reported and no voltage.

### Errors

- Strips over a plane come out 2 to 5 % above the closed form [30], squares of strip 1 to 3 % above
  theirs [31]. Finer grids change the loop of a stage of two transistors and a capacitor by 2 % with
  two and with four layers.
- The voltage agrees with ngspice within 0.1 % for 2 to 20 nH and 10 to 40 A.
- So the parts decide. Close to a plane they make up most of the loop: the stage of our test has
  5.6 nH on two layers and 1.6 nH with ground 0.21 mm below, flat parts make it 5.3 and 1.1.

### Left out

Losses in the ringing, which make it smaller; inductance of capacitors beyond that of their height;
what the source of the transistor shares with its gate, which makes it slower; capacitance between
the layers; the charge that a diode still holds when it has to turn off, which makes the opposite
edge ring as well.

## Edges

One line per signal that switched in a run and has a receiver with known thresholds:

- the slowest rise and fall, 30 to 70 % of the supply, over all runs;
- the lowest high level less the highest `vih` of its receivers, and the lowest `vil` less the
  highest low level, thresholds at the nominal supply. Runs in which a receiver's supply fell
  below 90 % after it had settled count only if there are no others: levels sink with the
  supply.
- the time allowed: for I2C by UM10204 [11], 1000 ns up to 100 kHz, 300 ns up to 400 kHz, 120 ns
  above, at the clock of the bus. Nothing for other signals; there is no standard for them.

A receiver is a pin that tells high from low and is not configured as an output or as an analog
input. The numbers are as good as the simulation they come from.

## Emissions

### The signal

A signal switches between two levels `A` volts apart, `n` times a second (up or down), with
edges that take `t` from one level to the other. `A` is the difference of the extremes in the
runs; `t` is 2.5 times the shorter one of the slowest rise and the slowest fall (they are timed
from 30 to 70 %), at least 2.5 ns. If none was timed it is 5 ns, and longer where the driver has to
charge a capacitor. `n` is counted. I2C counts with twice its clock, serial lines with at least
10 000 per second, because they send in bursts, and so do nets behind their resistors. Such a net with a
capacitor `C` behind a resistor or a diode moves by no more than `A' / (R n C)`, with `A'` of the signal it comes from and
`R` up to its driver: the rail of a clamp is charged once and stands still. The envelope of the spectrum, as a receiver 120 kHz wide shows it
(effective value):

    U(f) = A max(n, 120 kHz) / (sqrt(2) pi f) min(1, 1/(pi f t)) w(n)

`w` is what a quasi-peak detector makes of rare pulses, from CISPR 16-1-1 [12]: 0 dB from 10 000
a second, -4.6 dB at 1000, -12.6 dB at 100, -26.6 dB at 10, -41.1 dB at 1, straight lines in
between on logarithmic scales.

A net without an input is not counted in the runs. It gets rate and edges from its neighbour
across a resistor, an inductor or a diode, or from the gate of the transistor that switches it;
behind a resistor `R` its edges lengthen to `sqrt(t^2 + (2.2 R C)^2)`.

The current charges the capacitance `C` of the pins, tracks and capacitors of the net, by way of
the resistance `R` between them and the driver (25 ohms if the package does not say, never below
5). The simulation knows both, but not that the loop has an inductance: up to its resonance this
makes current and voltage larger, above it smaller. So the track is a line, `l` long, on which
waves run at `v = c/sqrt(3)`, with `Z = v (L_track + L)/l` (both inductances are explained
below) and `b = 2 pi f/v`. Where there would be one volt without the inductance, a point `y`
before the end of the line has

    volts(y) = k (cos(b y) - Z 2 pi f C sin(b y))
    amps(y)  = k (2 pi f C cos(b y) + sin(b y)/Z)
    k = sqrt(1 + (2 pi f R C)^2) / sqrt(volts1(l)^2 + R^2 amps1(l)^2)        volts1, amps1: with k = 1

Times `U(f)` this gives three numbers: `V`, the mean of the voltage along the track, `D`, its
difference between the ends, and `I`, the largest current. The loads add their largest current,
in place of `A` in the formula above, to `I`, and the voltage that it loses in the inductance to
`D`.

### The loop

The current returns through ground: tracks, vias and areas in every layer. Of all ways from the
ground pin of the receiver to that of the driver, fast currents take the one that encloses the
least. We look for it on cells of 0.5 mm: a step of the way costs its length times its distance
from the signal's track, across the laminate between the layers included. The sum is the area `S`. Without a way back
it is the area of the board. The field of a small loop, 3 m away, above a floor that reflects
[13]:

    E = 2 x 120 pi^2 (f/c)^2 S I / 3 m

Of a track longer than a sixth of the wave only that length counts.

### Cables

Every connector is taken to have a cable, 0.6 to 1.4 m long. Either one of them hangs down to
the floor and the others do not matter, or two lead away from each other, level. The worst
length counts, and the worse of the two ways.

A cable of length `l` is a line on which the current is a standing wave, of
`Zc = 60 (ln(2 l/0.4 mm) - 1)` ohms for a wire of that radius. The board at its end is a line
too, short and wide and open at its far end: `Xb = Zb/tan(2 pi B/wave)`, nothing from a quarter
wave on. On a board of `a` by `b`, `a` being the longer side, it is as long as
`B = (1 + 2a/b)/(2a/b) sqrt(a^2 + b^2)` [14], and `Zb = B/(c C)` gives it the capacitance of a
flat plate in the open, `C = 41 pF/m x sqrt(a b)` [23]. What a cable radiates is lost in a
resistance at the place where its current is largest, which is `n = 4 l/wave` quarter waves
long:

    r = 15 (0.577 + ln(2 pi n)) ohms,    r = 36 m^2 ohms if n < 1

36 ohms for one, 75 for the 13 of a metre at 1 GHz. `m` is what a short cable has of the current
times length of a whole quarter wave. A quarter wave on a floor concentrates what it radiates
3.28 times, so that its largest current `I` makes `E = I sqrt(30 x 3.28 r) / 3 m`, 20 V/m for
each ampere. Let `p = 2 pi l/wave`.

- **Between the board and a cable that hangs down**, a voltage `X` behind `R` ohms drives, with
  `m = sin p`,

      I = X / |(r + R) cos p + (Xb r/Zc) sin p + j ((Zc + R r/Zc) sin p - Xb cos p)|

- **With a ground wire beside it**, which joins the board with the floor or with a device there,
  both wires are a line of `Zo = 217` ohms (2.5 mm apart) with an open end. Half of the voltage
  at this end drives the ground wire, a rod on the floor with the board on top, and half of the
  rod's current returns through the signal's wire [15]: the line sees four times the impedance
  of the rod. With `q = p + arctan(Zc/Xb)`, `n = 2q/pi`, `m = cos(q - p) - cos q` and `Zc` for a
  radius of 1 mm, which does as well as both wires,

      Y = (sin q)^2 / (4 (r - j Zc sin q cos q))
      E = X sqrt(30 x 3.28 Re Y) / |cos p (1 + R Y) + j sin p (Zo Y + R/Zo)| / 3 m

- **Between two cables that lead away from each other**, a dipole. It concentrates 1.64 times,
  and the floor doubles its field. With `m = 1 - cos p`,

      E = 2 I sqrt(30 x 1.64 x 2 r) / 3 m,    I = X |sin p| / (2 |r - j Zc sin p cos p|)

A signal that leaves the board drives its cable with `X = U` behind its `R`, beside a ground
wire if the connector has one. None of these formulas takes more from it than the `U^2/4R` that
it can give. Any other signal reaches the cables of the board through its fields [15], with
`R = 0`:

- *by its voltage*. The charge of the track faces the same amount on the board and lifts the
  whole board by the voltage that lies between a charged plate and the place of the track:
  `X1 = V mu0 H / (4 a b (L_track + L)/l)`, `l` being the length of the track. `H` is the area
  between the track and the ground next to it. It counts more towards the edge, where the charge
  of a plate gathers: each step divided by `sqrt(1 - (1 - 2 gap/W)(2 s/W)^2)`, `W` being the
  width of the board across the step, `s` its distance from the middle and `gap` the one to the
  ground.
- *by its current*. The way back through a ground of limited width has the inductance `L`, the
  sum of `mu0/pi x gap x step/W` over the same root, `gap` now from the way back to the track.
  Its part of what the loop loses, `X2 = D L/(L_track + L)`, lies between one side of the board
  and the other.

`L_track = mu0/(2 pi) ln(8 t/w + w/(4 t))` per metre for a track of width `w`, `t`
above the nearest other layer that has ground there. A cable that hangs down is driven by `X1`, and by the share of `X2` by which its
own place on the way, 0 at the receiver, 1 at the driver, differs from the mean of the board.
Two cables that lead away from each other are driven by the share of `X2` by which their places
differ; `X1` drives both alike, and what one of them radiates of it the other takes back.

The phase between these parts is not known: `X1` and `X2`, and the fields of cable and loop, add
as squares. Of 200 frequencies between 30 MHz and 1 GHz the report shows the one that is closest
to the limit, for homes, at 3 m: 40 dBuV/m up to 230 MHz, 46 up to 960 MHz, 47 above, the
stricter one of CISPR 32 class B and 47 CFR 15.109 [16].

### Errors

The estimate is an upper one: it takes the worst length of cable and adds what may cancel. How
far it lies above the truth was measured with NEC2 [19], a full-wave program for wires, on grids
of wires as boards (below). In decibels by which the estimate is higher:

| | mean | standard deviation | smallest | largest |
|---|---|---|---|---|
| 120 random tracks on boards with one or two cables, at resonances of the cables from 55 to 912 MHz | 6.5 | 4.4 | -4.6 | 17.8 |
| 60 random tracks from 30 to 50 MHz | 4.2 | 2.7 | -2.8 | 8.5 |
| a track across a slot in the ground, 7 frequencies | 10.6 | 4.3 | 3.3 | 18.4 |
| a signal that leaves the board on a single wire, 3 boards, 30 to 1000 MHz | 5.3 | 2.0 | 0.8 | 10.1 |
| the same beside a ground wire, 2 boards, drivers of 25 to 2000 ohms, 30 to 1000 MHz | 3.1 | 1.7 | -0.1 | 7.1 |

- **Boards of more than two layers** were not compared with that program. The loop, its height and
  the inductance of the way back above a plane 0.21, 1.28 and 1.6 mm away agree with their formulas
  within 8 %, the cells being 0.5 mm.
- The largest differences belong to frequencies at which the two ways into the cable cancel each
  other. None reaches 20 dB, and five of the 180 tracks lie above 15 dB. More than 20 dB above
  the limit is therefore called an error, less a warning.
- **Only these cables.** One that hangs down and goes on along the floor, or one that is longer,
  may do more than any of 0.6 to 1.4 m between 30 and 45 MHz, where the longest of these is
  still shorter than a quarter wave.
- **The signal itself** is less certain than its way out. Edges are known only as slow as the
  simulation makes them, and above `1/(pi t)` the field grows as they get shorter: a driver that
  switches in 1.2 ns instead of 2.5 ns is 6 dB louder.
- NEC2 knows neither laminate nor plugs, the device at the other end of the cable or the hands
  that lay it. **No board of ours has been compared with a measurement in a chamber.** Between
  two layouts the estimate says well which one is quieter; whether a device passes is for the
  laboratory.
- The text of CISPR 16-1-1 was not at hand. The steps of `w` between rates are its well-known
  ones; the level at 100 a second follows from its calibrating pulse of 0.044 uVs, to about
  1 dB.

### Left out

Supplies, switching regulators, clocks inside of chips, resonances of the board and of its
areas, plugs and shields, what comes in from outside. A signal of which the runs know nothing is
not in the list.

## What is said about it

An error means that a limit is broken, a warning that it is close.

`demands` says before there is a layout how much copper keeps P003 silent: the track
on the component side that gets 10 K warmer with all that flows in a net in a scenario, or 30 K
with that of a busy second, and the vias that share it alike. 10 A need 12.5 mm of 35 um, or 2 vias
with a drill of 0.3 mm. The router goes by its own numbers, see docs/FAB.md: narrower tracks by
IPC-2221 [17], which only a board with planes keeps as cool, and with more vias.

| code | error | warning |
|---|---|---|
| P001 | a part is hotter than its `junction`, or than its `ambient` if it states no junction; the board is hotter than `board-temperature`, or 130 C if the source sets none | the same with a rise over the room that is 25 % larger |
| P002 | a pin gets less than its `operating` range asks for, losses in ground included, or copper loses more than 10 % of the supply | more than 3 %, or the pin gets too little when its regulator makes the least that it promises |
| P003 | the densest copper would get more than 30 K warmer than the board, see "Tracks and vias by themselves", or does so in the worst second alone, see "Pulses" | more than 10 K, or 30 K if the worst second lasted |
| P004 | an edge takes longer than its standard allows (I2C may fall in 300 ns at most), or a level misses a threshold | more than 80 % of the time, or less than 10 % of the supply between level and threshold |
| P005 | the estimate is more than 20 dB above the limit | it is above the limit |
| P006 | the air in the enclosure is as hot as the plastic can stand: PLA 57, PETG 69, ABS 87, ASA 100 C | less than 10 K are left |
| P007 | | a part with a stimulus in degrees gets more than 1 K warmer than the room |
| P008 | copper falsifies a measured current by more than 10 % | by more than 1 % |
| P009 | a transistor that turns off gets more volts than its rating, wherever the current runs inside the parts | the same by our estimate of that; or no capacitor lies beside a stage |
| P010 | a part or its leads stand where a heat sink should touch the board | |
| P011 | nets with more than 30 V between them for sure are closer than IPC-2221B allows | closer than 0.3 mm under the mask or 0.65 mm between pads, or it by the largest voltage that is possible |
| P012 | a contact of a connector carries more than its `max` over a scenario, or than the `peak-amps` of the part in a second | more than its `max` in a second, or it is not said which contact it is |

- P002 for ground counts in shares of the lowest supply.
- P011: columns B1 for layers inside, B4 for copper under the mask and A6 for pads of IPC-2221B, table
  6-1 [33]. The voltage between two nets is only known to lie between `max(|max a - max b|, |min a -
  min b|)` and the difference of the farthest extremes. Every two pieces of copper of such nets in
  one layer count, areas included; distances along the walls of holes and around the edge do not.
- P009 is an error only where the parts could be as flat as copper and it would still be too much.
- P003 for copper that would get beyond 300 C says no temperature but after how many seconds it
  burns off the board, by `pulse::Strip` with the current as it is at the start: 20 A in a track 0.2 mm
  wide take 6 ms, 4.5 ms by Onderdonk's formula, which lets no heat out. There the laminate
  decomposes, an estimate for so short a time, and copper that has lost it is gone at once: 6 A in
  0.38 mm of 17.5 um took 2.75 s [37], and 1.0 s here.
- P003 takes a track so wide that all of the net's current makes the reported density in it. A
  branch that carries less is narrower and gets less warm, and a short neck between wide copper less
  than a long track, so this errs to the safe side. The densest copper is that which gets warmest:
  thinner foil counts with its thickness.
- Where that alarms, the board is solved once more, as in "Temperatures", with the currents of all nets
  and nothing else that makes heat (`warmed`). Of a net counts the warmest place at which a current
  warms it, each place with the scenario that warms it most, and P003 says the smaller one of the two
  numbers: planes beside or below a track and a neck between wide copper only excuse. 3 A in 0.6 mm
  are 36 K warm on bare laminate and 25 K over ground on the other side of the board.
- P003 for a via counts the whole height of the board, also where the current leaves it before.
- P005: the estimate is an upper one, see its errors. Between the limit and 20 dB above it a
  device may well pass. Above, none of the errors that the method was found to make excuses it;
  slower edges than assumed still may.
- P006: the temperatures are those at which a bar bends under 0.45 MPa, from the filament guide
  of Bambu Lab; other makers differ by several degrees. The 10 K are for that, for screws that
  pull for years, and for the posts, which touch the board.
- P007: a sensor for the temperature of the room, and not a limit of it. The runs keep every part
  as warm as the room, so none of them shows it. 1 K is what one notices beside another
  thermometer; the best sensors state 0.1 to 0.2 K.

## What the referees found

### Closed solutions

| case | difference |
|---|---|
| strip of copper heated at its end, any place on it (heat) | 0.6 % |
| disc heated in its middle (Bessel functions) | 0.1 % |
| plate cooled evenly | 0.1 % |
| strip that ends between two heat sinks | 1 % |
| heat of a track of 0.5 and 2 mm with its current, 100 mm long, by its resistance when warm | 0.5 % |
| strip 0.2 to 0.6 mm wide, 0.21 mm above a plane inside, by Cohn's strip between planes [28] | 12 % |
| the same, 1 to 6 mm wide | 1.5 % |
| cuboids of Culham's paper: both constants of the law | 0.4 % |
| resistance of a strip, 0.3 and 3 mm wide, at 5 angles | 0.5 % |
| half a ring | 0.1 % |
| two round lands in a wide sheet, by mirror images | 0.6 % from 0.6 mm on |
| a strip that changes sides through 1, 2 and 4 vias of 0.3 and 0.6 mm, by mirror images | 0.3 % |
| what 30 mm more of a strip lose in each layer of four | 0.01 % |
| the barrels of a via, 1.18 mm longer to a layer further down | 0.1 % |
| current of one via of a row of 1, 3 and 6 | 0.1 % |
| loop of a metre by 1.27 mm, Paul's 100 uV/m [13] | 0.5 % |
| cable of a metre, Paul's 100 uV/m [13], against the wire that tests ours | 3 % |
| field for each ampere of a wire of a metre on a floor, by the sum of its dipoles, 30 to 1000 MHz | 1.8 to 9.7 dB above it |
| what a driver behind 5 to 500 ohms can give, `U^2/4R` | never above it |
| resistance of a wire 1 to 13 quarter waves long, by the integral of its field | 2 % |
| envelope of a trapezoid against its integral | never below it |
| time for copper alone to 130, 250 and 1085 C, Onderdonk's formula [24] | 0.8 % |
| energy of a leg without a current, `C V^2` per period | 1 % |
| inductance of a strip 1 to 3 mm wide, 0.2 to 1.5 mm above a plane [30] | 5 % |
| square of strip, 10 and 20 mm [31] | 3 % |

### Finite elements

`tests/referee.py` computes heat and drops a second time, written from this document: triangles
that follow every outline, 0.1 mm long at the copper for heat and 0.05 mm for voltages, and ten
layers of laminate. It solves everything twice, the second time with elements twice as large,
and extrapolates. Coarser by another factor of two, its own numbers change by 0.3 %, by 1 % for
a single pad of 0.6 mm. Boards are random: 4 to 6 parts with pads of 0.6 to 3 mm, a module on
leads, tracks from 0.5 mm at any angle, areas with windows, vias, enclosures. 442 temperatures
of parts, 7825 cells and 46 drops were compared, and 18 boards of four layers later; the tests
repeat three of them.

It found that tracks were up to 30 % too hot as long as cells joined narrow copper with the
laminate below without the resistance of narrowing, and small pads up to 5 % off before the rim
of areas had its exact formula. A first version of the referee had square elements, and depended
by 3 % either way on how a small pad lay on them.

`tests/pulse.py` does the same for pulses with scikit-fem [25]: half of the cross-section,
squares from 3 um at the copper on, 10 steps for every doubling of the time. Strips of 0.2 to 5 mm,
35 and 70 um, on 0.8 and 1.6 mm of laminate, after 0.01, 0.1, 1 and 10 s.

### ngspice

`tests/losses.rs` lets ngspice [26] turn a transistor on and off, with the equations of the
simulator written as sources, and compares the heat of ten edges: 0.5 to 40 A, 12 to 48 V, a
transistor in SOT-23 and one for 60 V with a milliohm and a half. The same with an inductance in the
way of the current gives the voltage of P009: five cases, 1 to 12 ohms at the gate, 19 to 59 V.

### NEC2

`tests/antenna.py` builds a board as a grid of wires a metre above a floor of metal, with a
track, its driver and its load, and cables, and looks for the largest field at 3 m, 1 to 4 m
high. Random tracks count with the worst of these: each cable alone hanging down, 1 m long at
its own resonances and 1 to 1.4 m below 50 MHz; and both of them level, 0.6 to 1.4 m. Its tables
are in the tests.

The program itself puts 39.6 + 22.7j ohms on a quarter wave of wire, 1 mm thick, above such a
floor; books give 36.5 + 21.3j for an infinitely thin one. Half the cells change the field of a
track by 1.9 dB at most and 0.4 dB on average, finer cables that of a signal that leaves by
0.5 dB. Two wires side by side need segments side by side: with others the program is wrong by
up to four times.

It found that the first estimate was up to 35 dB too high above 300 MHz, for three reasons: the
loop's own inductance limits its current; a cable sees only the share of the voltage that
belongs to its place; and the field of a cable longer than half a wave does not grow with its
length. The second one was up to 26 dB too high for signals that leave the board below 50 MHz,
where no cable is long enough for the resonance that it assumed.

### Measurements of others

| what | measured | computed |
|---|---|---|
| chip resistor 0603 on its test board, film to air [7] | 250 K/W | 224 |
| its solder joint at 0.2 W | 40 K | 33 |
| chip resistor 1206 | 157 K/W | 182 |
| AO3400A on a square inch of 2 oz copper [3] | 100, at most 125 K/W | 118 |
| BSC014N06NS, 5 x 6 mm with a die pad of 0.8 K/W, on 6 cm2 of 70 um copper [32] | at most 50 K/W | 51.0 |
| TO-252 on 19 boards of 76 x 114 mm, 1 W: 49 to 1200 mm2 of 70 um copper on top, 0 to 36 vias, up to 5505 mm2 below [39] | 30 to 131 K/W | 28 to 135, by -8 to +22 % off, +6 % on average |
| the same after 10 s and 100 s of 1 W: 300 mm2, 1200 mm2, a land of 49 mm2 over 5505 mm2 | 17 and 43, 14 and 26, 14 and 23 K | 20.8 and 51.5, 16.2 and 29.7, 17.0 and 23 |
| the same, a bare land of 49 mm2: the body, whose heat capacity is left out, is slower | 33 and 98 K | 61 and 122 |
| AMS1117 with 15 K/W inside, on six boards of 1000 and 2500 mm2 [40] | 55, 55, 65, 80, 60, 65 K/W | 58, 59, 72, 91, 72, 74 |
| four chips with a die pad on the board of JESD51-7, vias to a plane: DRV8323H, DRV8313, TPS62130, LMR16030 [35] | 32.1, 31.1, 45, 42.5 K/W | 29.7, 29.0, 44.4, 37.2 |
| AP2112K without a heatsink [4]; ours on the board of the sample | 184 K/W | 217 |
| tracks of 0.25, 0.5, 1 and 2 mm with the current of IPC-2152 [21] for 20 K | 20 K | 17.4, 17.3, 16.7, 16.1 |
| the same with the current of IPC-2221 [17] | 20 K | 15.1, 18.5, 22.1, 26.3 |
| tracks by themselves, 0.69 mm with 4.75 and 6.65 A, 5.1 mm with 4.75 and 8.55 A, 64 um of copper [36] | 41, 89, 5.5, 15.5 K | 54, 120, 4.4, 14.2 |
| their vias of 0.25 mm, above the track | -1.5, -5, 1, 4 K | 2.0, 3.9, 2.0, 6.5 |
| 2.5, 5 and 44 mm by themselves with 5, 10 and 50 A, 62, 62 and 42 um [38] | 8 to 9.5, 10 to 20, 21 K | 12.1, 20.3, 27.2 |
| 0.38 mm of 17.5 um with 6 A until it is gone [37] | 2.75 s | 1.0 |
| board of 100 x 62 mm in half of a closed housing, 3.83 W [20] | 30 K | 35.6 |
| the same board upright in the open, 5.55 W [20] | 30 K | within 10 % |
| air inside to room, plastic and metal cabinets [22] | 3.5 to 5.5 W/m2K | 4.9 and 5.3 |

### The sample

`examples/sentinel` with a layout placed by hand: 0.11 W in a closed PLA case in a room of 50 C.
The air inside reaches 53 C, the warmest spot 57 C, the regulator 62 C of 150 allowed; copper
loses 1.3 mV of 3.3 V; the loudest signal is 2.5 dB below the limit: the serial line on its way
out of the case. No finding. Each mistake made on purpose gives the one it should: a regulator
without copper, a thin supply track, weak pull-ups, weak levels, a fast clock, a fast clock
without ground. The whole report takes 0.7 s of computing.

The board that `nihilo fab` places and routes for it, 50 x 38 mm with 80 vias, was judged once
with the watts and currents of its exact simulation: 54 C inside, the board up to 60 C, the
regulator 65 C, the sounder 62 C of 70 allowed, 0.6 mV lost, the loudest signal 12 dB below the
limit, no finding.

## Sources

1. K. Azar, J. E. Graebner, "Experimental determination of thermal conductivity of printed
   wiring boards", SEMI-THERM XII, 1996.
2. JLCPCB, "PCB manufacturing & assembly capabilities", average hole plating 18 um, looked up
   2026-12-23.
3. Alpha & Omega Semiconductor, AO3400A datasheet.
4. Diodes Incorporated, AP2112 datasheet.
5. SMF5.0A datasheet of the maker named in the registry.
6. Sensirion, SHT4x datasheet.
7. Vishay, document 28844, "Thermal management in surface-mounted resistor applications", 2011.
8. J. R. Culham, M. M. Yovanovich, S. Lee, "Thermal modeling of isothermal cuboids and
   rectangular heat sinks cooled by natural convection", IEEE Trans. CPMT-A 18(3), 1995,
   equations 1 to 5.
9. K. G. T. Hollands, T. E. Unny, G. D. Raithby, L. Konicek, "Free convective heat transfer
   across inclined air layers", J. Heat Transfer 98, 1976.
10. IEC 60028, resistance of annealed copper.
11. NXP, UM10204, "I2C-bus specification and user manual".
12. CISPR 16-1-1, response of quasi-peak receivers to pulses, bands C and D.
13. C. R. Paul, "Introduction to Electromagnetic Compatibility", 2nd ed., 2006, section 8.1.
14. C. Zhu, T. Hubing, "Maximum Radiated Emission Calculator: I/O Coupling Algorithm", Clemson
    University CVEL-13-045, 2013, equations 29 to 34, after S. Deng, T. Hubing, D. Beetner, IEEE
    Trans. EMC 50(1), 2008.
15. C. Zhu, T. Hubing, "Maximum Radiated Emission Calculator: Common-mode EMI Algorithm",
    CVEL-13-051, 2013, after C. Su, T. Hubing, "Imbalance difference model for common-mode
    radiation from printed circuit boards", IEEE Trans. EMC 53(1), 2011, and M. Leone, IEEE
    Trans. EMC 43(4), 2001.
16. 47 CFR 15.109(a): 100, 150, 200 and 500 uV/m from 30, 88, 216 and 960 MHz. CISPR 32 class B:
    40 and 47 dBuV/m from 30 and 230 MHz.
17. IPC-2221, generic standard on printed board design, conductors on outer layers.
18. D. W. Peaceman, "Interpretation of well-block pressures in numerical reservoir simulation
    with nonsquare grid blocks and anisotropic permeability", SPE Journal, June 1983.
19. G. J. Burke, A. J. Poggio, "Numerical Electromagnetics Code (NEC) - Method of Moments",
    1981; used by way of PyNEC 2.4.1.
20. Phoenix Contact, datasheet of housing 1019723 with a table of the power it gives off, looked
    up 2026-12-23.
21. IPC-2152, chart for tracks in general, after a fit published by smps.us.
22. Rittal and AutomationDirect, how they calculate the heat of cabinets.
23. S. Finch, "Electrical capacitance", 2014, a note to OEIS A249205: 0.3668 times
    `4 pi epsilon0` times the side for a square. A computation of ours with charges on small
    squares gives the same, and 1 % more for a plate of 3 by 2.
24. E. R. Stauffacher, "Short-time current carrying capacity of copper wire", General Electric
    Review 31(6), 1928.
25. T. Gustafsson, G. D. McBain, "scikit-fem: A Python package for finite element assembly",
    JOSS 5(52), 2020.
26. ngspice 42, https://ngspice.sourceforge.io.
27. JLCPCB, "Controlled impedance PCB layer stackup", JLC04161H-7628 and JLC06161H-7628, for
    boards 1.6 mm thick, looked up 2026-12-24. Another thickness goes to the laminate in the
    middle, which is our guess.
28. S. B. Cohn, "Characteristic impedance of the shielded-strip transmission line", IRE Trans.
    MTT-2(2), 1954: the same field, with the conductivity in place of the permittivity.
29. C. Hoer, C. Love, "Exact inductance equations for rectangular conductors with applications to
    more complicated geometries", J. Research NBS 69C(2), 1965, without thickness.
30. E. Hammerstad, O. Jensen, "Accurate models for microstrip computer-aided design", IEEE MTT-S,
    1980, without laminate.
31. F. W. Grover, "Inductance Calculations", 1946: squares of wire, a strip being as good as a wire
    of a quarter of its width as radius.
32. Infineon, BSC014N06NS datasheet, revisions 2.5 and 2.6; the board, 40 x 40 x 1.5 mm, as in the
    datasheet of its sister BSC014N06NSSC.
33. IPC-2221B, "Generic Standard on Printed Board Design", table 6-1, as Altair prints it in the
    help of PollEx, "IPC Material".
34. maxon, catalogue page of the EC 45 flat, 50 W, articles 339285, 251601, 339286 and 339287, lines 1
    to 22.
35. Texas Instruments, datasheets SLVSDJ3 (DRV8323), SLVSBA5 (DRV8313), SLVSAG7 (TPS62130) and
    SNVSAH9 (LMR16030), tables of thermal information; the board after SPRA953D, table 3-1.
36. D. Brooks, J. Adam, "Thermal modeling", Printed Circuit Design & Fab, February 2016,
    https://pcdandf.com/pcdesign/index.php/magazine/10604thermal-modeling1602. The room is not
    stated; 25 C are taken.
37. D. Brooks, J. Adam, "How do traces fuse/melt", Signal Integrity Journal,
    https://www.signalintegrityjournal.com/articles/1704-how-do-traces-fuse-melt.
38. Texas Instruments, SBOA533A, tracks of 76 mm ordered with 35 um, cut and measured; the rises are
    read off its curves.
39. ROHM, application note 64AN140E, "TO252 Package Thermal Resistance Information", April 2022: values
    read out of its drawings. 3 K/W are taken inside the part, which its curves suggest.
40. Advanced Monolithic Systems, DS1117, table 1.
