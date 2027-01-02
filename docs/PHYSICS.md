# Heat, copper, edges, emissions

How Nihilo computes heat, lost volts and emissions of a finished board, what that leaves out, and how large the error
is. None of it is a full field solver. Formulas take metres and kelvin unless a unit is given; numbers in brackets are
sources at the end.

| number | how far to trust it |
|---|---|
| rise of a board or a part over the room | to a quarter, both ways |
| the same for a tab or an exposed pad with nothing but `theta-ja` | far too large: state `theta-jb` |
| volts lost in copper | the true loss is 10 to 20 % larger |
| what copper adds to a measured current | to 3 %, or up to a third too large where solder covers the pads |
| rise of a track by itself, for P003 | 20 % too small to 40 % too large |
| rise of copper within seconds | up to 18 % too large |
| volts of P009 | as good as the estimate of what lies inside the parts |
| emissions | 3 to 11 dB too high on average, 18 dB at most, 5 dB too low at worst; never measured in a chamber |
| edges, levels, contacts | as good as the simulation they come from |

## Which load counts

Watts and amperes are averages over a scenario, or over one of its busy seconds, in which a part or all together took
clearly more.

- **Heat.** Every part and the copper of every net count with the scenario that heats them most. Of a scenario shorter
  than a second the second half counts, or all heat spread over a whole second if that is more.
- **`lasting`.** A load that is on for a tenth of a scenario makes a tenth of its heat. So the board is solved again
  with every part and net as hot as in its worst second, for good. What breaks a limit only there is a warning. If it
  can last, write a scenario in which it does.
- **Once in a while.** A scenario that says `once in T` adds what it makes beyond the usual heat, times its share of `T`. Several of them add up. Each is
  followed once more in time, on a board at rest under the usual heat, with its average for as long as it lasts, or its heat spread over one second if it is shorter.
- **Seconds** are counted from the start: what is on for less than two may be cut in two and count with a part of its
  power.
- **Volts** are lost at once: one second with too few is an error like a whole scenario, and what is on for less than a
  second loses more than its average. The currents of a net flowed at one time; parts that take turns are not added up.
- **Left out.** Of a converter or a motor bridge `fab` takes the mean of the pulses. It compares that with the pulses in
  two short stretches (S026), but holds no peak within a pulse against a rating; `nihilo sim --exact` plays every pulse.
  All values of parts are nominal here; `redteam` takes the corners of their tolerances through its usual scenario
  alone, unless the source says `differs`. A spark into a gate or into the wires of a transceiver is not judged.

## Heat

### What is solved

The board is a plate of laminate with two to six layers of copper.

- **Laminate**: the outline with its round corners, less the holes that are not plated. It conducts 0.81 W/mK along the
  board and 0.29 W/mK across it [1].
- **Copper**: pads, tracks, vias and areas of all nets, joined where they touch, 385 W/mK, as thick and as deep as in
  "Voltage lost in copper". A pad with a hole is copper all over.
- **Plated holes** join all layers: a tube of copper 18 um thick [2] outside the finished drill, with solder in it,
  50 W/mK, if a lead goes through; a via is hollow.
- **Parts**: the watts enter the junction. From there a resistance `R` leads to the copper under the pads, spread over
  them by area. So `junction = mean over the pads of the board's temperature + watts*R`. A part without a pad gives its
  heat to the air alone.
- **Raised parts**, 0.5 mm or more above the board, are a node of their own. Leads of brass, 110 W/mK, join them with
  their pads: as long as the gap, each half as large in section as width times height of its drill. Without leads `R`
  joins them. Top and sides give heat to the air. The board below sees the body across a gap.
- **Heat that grows**: the simulator has its models at 25 °C. All heat of a coil grows like the resistance of copper, of
  a relay only what the current of its coil makes in it, that of its contacts not at all; that of a transistor with
  `T^1.5` as far as its current makes it in the channel: mean times largest current times the resistance at the gate
  voltage of the run, at most all its heat, which errs to the warm side. Heat of edges, and of a transistor that is not
  driven to the end, stays. In a chip that switches a load itself, with up to 2 ohm and no linear regulator, the square
  of the largest supply current counts. Growth ends at 1085 °C, where copper melts. The report states the watts at the
  temperature found.
- **Currents** warm their copper by `t*E^2` of the field in "Voltage lost in copper", and the barrels, half in each of
  the two layers; 0.39 % more for each kelvin above 20 °C. A net that would not warm the thinnest track by 10 K is left
  out.
- **Heat sinks** have one temperature. The board below one gives its heat to it through the stated resistance of the
  pad, and none to the air; the sink gives it to the room through its own, also out of an enclosure.
- **A plate behind air**, `gap 3mm`: a heat sink that takes what still air, or air that turns over where the lower face is the
  warmer one, and radiation carry across. Each spacer adds a ring of metal around its screw, of the stated width, and twice 1e-4 m2K/W where it
  is pressed on, an estimate: measured ones reach from 5e-6 to 5e-4. The heat gets to it through the laminate where no copper reaches the
  screw. The screws are left out. With thick copper three such plates agree within 1.5 % with the sum by hand.

### From junction to board

`theta-jb`, from the chip to the copper below its pads, is `R`. State it for every part with a die pad: all heat then
goes through the pads at least half as large as the largest one. Otherwise `R` is an estimate in K/W, `A` being the size
of the body in mm2 with no side below 0.3 mm:

- `0.6*theta-ja` where the package states that, junction to air;
- `68/sqrt(A)` for resistors, capacitors and inductors;
- `340/sqrt(A)` for anything else, without a die pad.

`theta-ja` contains the board on which it was measured. By datasheets that have both numbers the way to the pads is 0.45
to 0.65 of it for SOT-23, SOT-25, SOD-123FL and DFN-4 [3-6]: there `R` is 8 % too small to 33 % too large. With a tab or
an exposed pad it is 0.2 to 0.3, and `R` two to three times too large.

### Air

- **In the open** the board lies flat with nothing near it. Every point of its surface, the narrow sides included, loses
  `h*(T - room)`, with `h` taken at the temperature right there [8]:

      h = h_convection + 0.9*sigma*(T^2 + room^2)*(T + room)
      h_convection = k/L*(S + F*G*Ra^(1/4)),    L = sqrt(surface of the board)
      S = (3.192 + 1.868*x^0.76)/sqrt(1 + 1.189*x),    x = height/sqrt(width*depth)
      F = 0.670/(1 + (0.5/Pr)^(9/16))^(4/9)
      G = 2^(1/8)*(height*(width + depth)^2/(width*depth + height*(width + depth))^1.5)^(1/4)

  The height is the thickness of the board; raised bodies use their own size. Air has the mean temperature `T_f` of
  surface and room:

      k = 0.0263*(T_f/300)^0.86,    nu = 1.589e-5*(T_f/300)^1.77,    alpha = 2.25e-5*(T_f/300)^1.85
      sigma = 5.67e-8,    Pr = 0.71,    Ra = 9.81*(T - room)*L^3/(T_f*nu*alpha)

- **A gap** of thickness `s` passes `Nu*k/s` [9]: `Nu = 1 + 1.44*[1 - 1708/Ra]+ + [(Ra/5830)^(1/3) - 1]+` with `s` as
  the length in `Ra` if the lower side is the warmer one, else 1. Radiation across it: `sigma/(2/0.9 - 1)` in place of
  `0.9*sigma`.

### Moving air

`air 5m/s` in a scenario says that air of the room goes along both faces of the board from then on. The simulation knows nothing of it. **The speed is
the word of the author**: no fan, duct or inlet is computed, and nobody has measured it.

- `h_convection` is the larger one of that above and the mean of a plate of one temperature [42], `Re = speed*L/nu`:

      Nu = 0.664*Re^(1/2)*Pr^(1/3)                up to Re = 5e5
      Nu = (0.037*Re^(4/5) - 871)*Pr^(1/3)        above

  Nobody says from where the air comes, so `L` is the side of the board, or of a raised body, that gives less. Where both kinds
  are about as strong they add up to at most 1.22 times the stronger one, `(1 + 1)^(2/7)` across a level plate [42], and air that goes down
  hinders the other kind: neither is counted. Radiation goes on as in still air.
- Every point gets the mean. A laminar layer takes twice as much at a sixteenth of the way, and half of the mean where it leaves the
  board: what is hottest should not lie there. Parts that stand in the way whirl the air up, which helps, and leave a lee behind them.
- Heat sinks keep the resistance that the source states, gaps behind them their still air, and the current that a track may carry (P003) is that in still air.
- **Each load has its own air.** A scenario is cut where its air changes, and each stretch counts with its own watts and amperes. Those with
  the same speed belong together like scenarios without any, and get everything of "Which load counts": the scenario that heats a part most, for good, and the worst second as a warning.
- **Before the air comes** a load lasts as long as it does in the scenario, on a board at rest under the loads in still air.
- **After it has stopped** the board starts as hot as the wind and its load kept it. It gets the watts of the worst second of the stretch, until all heat of
  the stretch is spent: in no other order would the same heat make it hotter. That must not break a limit. If the scenario
  ends so, what its last second takes, or its second half if that is shorter, goes on for good in still air.
- **Without the air** the load of each speed is computed once more, from the same rest: how hot it would get, and when the first limit is passed. The report and
  `order.md` say it, and P016 warns if no scenario ends with still air behind a load that needs the wind.
- Attacks and faults (`redteam`, `faults`) are judged in still air.

### In an enclosure

Three nodes are added: the air inside, the inner and the outer face of lid and sides.

- The floor passes no heat, and neither does the solder side of the board, which faces it.
- The air from the board to the lid is one gap as above, from the mean temperature of the board's upper laminate to that
  of the inner wall. Every surface in there passes twice the coefficient of that gap to the air: the upper side of the
  board, raised bodies, the lid, and the sides down to the board.
- Board and raised bodies also radiate to the inner wall, as across a gap. The narrow side of the board sees the wall
  across `gap`.
- The walls conduct over the outside of lid and all four sides, through `wall`: PLA 0.13, ABS and ASA 0.17, PETG and PC
  0.20, aluminium 150, others 0.15 W/mK. Outside they lose heat to the room as a cuboid at one temperature.

### How it is solved

The report has cells of 1 mm, larger ones above 150 cm2 of board, computed on cells of half that size with layers of
laminate about 0.52 mm thick, at least one between two foils.

The coefficients of the surfaces follow the temperatures, up to 40 times, until less than 1e-4 of the heat goes astray;
`imbalance` is the share that the room does not receive. The report shows the warmer side of every cell, or the air
where there is no board.

### Errors

- **The method** is good to 4 % of a rise, which tests hold: finite elements, written from this document, compute random
  boards a second time (`tests/referee.py`). On 46 boards the rise of parts was 0.7 % too small on average and never
  more than 3.3 % off, cells of the map 3.2 % of the largest rise; on 18 with four layers it was 0.8 and 2.8 %. The
  tests repeat three of these boards. Closed solutions for strips, a disc and a plate agree within 1 %. A strip 0.2 to
  0.6 mm wide right above a plane inside passes 5 to 12 % too much heat down to it [28], and is as much too cool against
  the plane.
- **The numbers that go in** weigh more: laminate, foil, how the air moves. Against measurements (below) rises come out
  20 % too small to 22 % too large, on 19 well documented boards 6 % too large on average. Hence the quarter. A SOT-223
  on 4.5 x 5 inches came out 17 and 55 % too warm against two published series, without an explanation or a test.
- **In an enclosure** it is too hot: floor, wires and what parts lose below the board do not count. A slotted or open
  case, which runs cooler, is not modelled.

### Left out

- **Too hot without** heat through cables, floor, and screws without a `heatsink .. gap`, heat from the body of a part straight into the air or the
  board below it, and a fan of which no scenario says anything.
- **Too cool without** the sun, neighbours, solder mask below a heat sink, some 0.1 K/W on 9 cm2, and losses of a
  `bridge` at its edges, which the simulator does not have.

### While a load lasts

From the temperatures at rest under the average the same network goes on in time under the heat of the worst second
(`endurance`, `heat_after`). P001 says the seconds for what would get too hot. `fab` and `view` print the hottest part
after ten minutes and for good, if that is 1 K more than under the average. To ask what 10 A do in ten minutes, write a
scenario that draws them for two seconds.

Laminate stores heat with 1.9 MJ/m3K, an estimate good to some 15 %, copper with 3.45. So do

- a part whose package says what it weighs (`mass`), with 0.385 J/gK, that of copper; resin and ferrite hold more. Its body
  hangs on its pads through the resistance to the board, not on its inside: a chip is hot long before its housing;
- a heat sink that says it (`weighs 40g of aluminium`);
- the lid and the walls of the enclosure by their volume, printed ones with 1.1 MJ/m3K, an estimate on the low side.

What weighs something and does not say so warms later than said, never sooner.

A strip heated at its end agrees with its series within 1 % from three seconds on, within 6 % after one. A heat sink agrees with
`P R (1 - exp(-t/RC))` within 0.5 %. Eight points that ROHM measured on a TO-252, 10 and 100 s after the load came, come out 0 to
18 % too high; without the 0.33 g of the part the worst was 85 % too high.

## Voltage lost in copper

### What is solved

For each supply net and for ground the potential `V` in all layers: `div(t*grad V) = 0` apart from the contacts, `t`
being thickness over resistivity, with

- `1.724e-8*(1 + 3.93e-3*(T - 20 °C))` ohm metres, annealed copper [10], in the warmest room that the design states;
- one potential for each pad that carries a current, with its solder, and for the outside of the plating of each hole;
- holes as resistances `rho*length/(pi*(drill + 18 um)*18 um)` from each layer to the next, also where the net has no
  copper around them;
- foil `copper` thick outside and 15.2 um inside [27]. Two layers are apart by the thickness of the board; in the usual
  build with four 0.2104 mm of laminate lie below the outer foils and 1.065 mm in the middle;
- the pins that feed the net at one voltage, the others taking their current at their pads.

`worst_volts` is the highest voltage at a feeding pin less that at the pin that gets the least. A pin that no copper
connects with a source loses the whole supply. Cells have 0.2 mm, at most 200 000 per layer.

### Who carries how much

Pins with a negative current feed the net, else the output of a regulator, the connector by which power comes in, or the
strongest part that leads to another net. A switch, a fuse or a coil between two supplies of the same voltage passes its
current on to the one that nothing else feeds.

What a part of the `harness` takes leaves through the contact that the source plugs it into (`lamp.PLUS -- out.P1`) and
comes back the same way. If the source names only the net, its connectors share it alike, and the report says `assumed`.
What a shunt or a switch passes and no part takes leaves by a cable, if one hangs there.

Nets behind a transistor or a fuse, and supplies of which nobody can tell what feeds them, are solved for the heat of
their copper, not for lost volts. The pin known to carry most feeds the others (`paths`); what none is known to take
goes to the pins of which nothing is known. If there are several, that is `assumed`, and P003 is a warning at most.
Inputs, gates and capacitors count as nothing, and signals that would not warm the thinnest track by 10 K are left out.
The contact between the two transistors of a leg carries what both carry.

### What is reported

Each net with the scenario or second in which it loses most. `tightest` is the pin that keeps least above its
`operating` minimum, `dense_amps` the current in the net when its copper gets warmest; both are looked for in all
scenarios.

- `amps_per_mm`: the largest current per width of copper, a mean over squares of 0.5 mm, 1 mm away from the pads and
  0.5 mm from the holes at which currents enter if there is such a place.
- `second_per_mm`, `second_amps`: the same for a busy second, where that gets warmer.
- `via`, `second_via`: the hole without a lead that gets warmest, with the current of its fullest stretch.

### Errors

- **The method** is good to 3 % of a drop, which tests hold. A straight strip has its resistance within 0.5 % at any
  width and angle, vias within 0.3 %; between two round lands of 0.34 mm it is 3.3 % off, from 0.6 mm on 0.6 %. Against
  finite elements the worst drop was 0.6 % too small to 2.3 % too large on 46 random boards, at most 2.8 % off on 18
  with four layers.
- **Left out** are the resistance of solder and pins, foil thinner than ordered or less pure, and copper warmer than the
  room, 0.4 % per kelvin: the true loss is 10 to 20 % larger. P002 leaves room for it. Lone narrow tracks may be plated
  thicker: ordered with 35 um, some had 62 [38] and lose 45 % less. So a track is no shunt and no fuse.
- **Pulses** warm copper by the square of a current; here the average of its magnitude counts. A motor that is fed a
  quarter of the time warms its tracks like twice the average reported.

## Measured currents

A resistor of 0.1 ohm or less measures a current if another part has an analog input on both of its nets, or on one and
its ground on the other, also behind a resistor of its own. The potential of both nets is solved as above, but the
current enters the shunt only where its body covers its pads. `extra_volts` lies between resistor and taps on both sides
together, each side in its worst scenario or second, other currents in the same copper included. `P008` compares it with
`amps*ohms` where the shunt carries most.

Against a strip whose squares can be counted it is 3 % too low with taps at 1 mm, 0.5 % at 5 mm. Left out are solder on
the free part of the pads, which makes the true mistake up to a third smaller, inductance, and the resistor's own
tolerance. A current that changes its direction, as in the phase of a motor, has no average and is not judged.

## Pulses

How warm copper gets while a stalled motor or a short circuit lasts (`pulse::Strip`). The copper is long against its
width `w` and of one temperature across it. If it gave nothing away, `J` amperes per square metre would take, by the law
of Onderdonk [24] (`alone_seconds`),

    t = 3.45e6/(1.724e-8*3.93e-3*J^2) * ln(r(T)/r(T0)),    r(T) = 1 + 3.93e-3*(T - 20 °C)

On a board it warms the laminate, 1.9 MJ/m3K, slice by slice. With lengths along the board divided by `sqrt(0.81/0.29)`
that conducts 0.29 W/mK in all directions, and at the distance `z` heat passes through `pi*(w/4 + z)` metres per metre
of copper [18]. Beyond the thickness of the board it runs along it to both sides.

- **Errors.** Against finite elements in the cross-section [25], for 0.2 to 5 mm and 0.01 to 10 s, tests allow a rise
  1 % too small to 18 % too large. The heat capacity of laminate is an estimate: 15 % of it are 8 % of a rise.
- **Left out** are air and other copper, so it is too warm after some ten seconds, and the heat that melting takes. The
  computation ends at 1085 °C, P003 at 300 °C: there, by estimate, a real track loses its board. Bond wires and
  transistors are not judged: packages do not say what they stand.

## Tracks and vias by themselves

What P003 judges by, and what `demands` asks for before there is a layout: 10 A need 12.5 mm of 35 um, or 2 vias with a
drill of 0.3 mm.

**A track** (`Strip::rise`) is long against its width `w`, on a board of the thickness `t` with no other copper. Its
heat passes the laminate below as in "Pulses" and spreads along the board to both sides, whose faces give it to still
air and by radiation, `h` for both together:

    rise = q*(R + 1/(h*w + 2*sqrt(h*0.81*t))),    R = ln(1 + 4*t/(w*s))*s/(0.29*pi),    s = sqrt(0.29/0.81)

`q` are the watts per metre at the temperature found, `h` is that of a level board of 100 x 100 mm by the laws of "Air".
Layers inside count the same: IPC-2152 [21] has one chart for both.

**A via** (`rest::Barrel`) is a wall of copper, 18 um thick and as long as the board is thick, cooled at both ends. Its
middle is `P*L/(8*k*A)` warmer than those, and each half of its heat `P` spreads in the layer that it meets, on top of
what the tracks do.

Against measurements (below) tracks come out too cool only where they are 5 mm wide and get less than 20 K warm. The
chart of IPC-2152 is met to +7 and -16 % from 10 to 30 K and 0.25 to 5 mm. Planes and wide copper beside a track cool
it, which is not counted.

## Losses

What the two transistors of a leg between a supply `V` and ground turn into heat while they switch a current `I` that a
coil keeps constant (`losses::Leg`), by the parameters of their `model`. No command prints it, and the heat of a board
does not contain it.

- **Conduction**: `I` times the voltage at which the model carries it, for its share of the period. `kp` and `rds`
  change with the absolute temperature, `R ~ T^1.5`, an estimate for all of them: AO3400A [3] states 1.56 times from 25
  to 125 °C, DRV8871 1.55, this gives 1.54.
- **Edges**: the integral of `channel*vd` beyond conduction, the charge of both drains included, `Cother = cds + cgd`
  being that of the other transistor:

      Cgs*vg' + Cgd*(vg' - vd') = (Vdrive - vg)/Rgate
      (Cds + Cother)*vd' + Cgd*(vd' - vg') = I - channel(vg, vd) - diode(vd)

- **Dead time**: `I*Vf` in the body diode of the transistor that takes over, twice per period. If the current does not
  bring the middle to the other side in that time, this transistor turns on against the rest `Vr` and loses `C*Vr^2/2`,
  `C` being `cds + cgd` of both.
- **Recovery** of that diode: its charge, if the caller gives it, times `V`, all in the transistor that forces it off,
  which is more than the truth.
- **Gate**: `(Cgs*Vg + Cgd*(Vg + V))*Vg` per period, in driver and resistors.

ngspice [26] finds the heat of an edge with the same equations within 0.5 %. No real stage was compared. A real drain
has several times its nominal capacitance below a few volts, so parameters fitted to the gate charge at half the rating
are good for that voltage. Left out are inductance of source and loop, losses in cores, and thresholds that move with
the temperature.

## Motors

`nihilo_physics::motor` takes a motor as winding and housing, with the numbers that datasheets state: `R1` from winding
to housing, `R2` from housing to air, and both time constants, which give `C1 = t1/R1` and `C2 = t2/R2`. No command
prints the result.

    C1*dTw/dt = P20*(1 + 3.93e-3*(Tw - 20 °C)) - (Tw - Th)/R1
    C2*dTh/dt = (Tw - Th)/R1 - (Th - Tair)/R2 + Pother

`P20 = 3/2*I^2*R` for three phases, `R` between two terminals at 20 °C and `I` effective in each wire, star or triangle.
Where `P20*3.93e-3` exceeds what cools the winding it runs away. `Pother` is heat of iron, bearings and of a board on
the housing.

ngspice agrees within 0.05 K, also for a stall of 8 s. maxon's EC 45 flat, 50 W [34], shall get to 125 °C with its
nominal currents. By the four numbers of its catalogue the two fast windings get to 122 °C, those with 3480 and 2360 rpm
only to 107 and 92 °C, 0.82 and 0.67 of the rise. **For a motor that turns slowly take half as much rise again.** Left
out are magnets that weaken when warm, and currents that crowd in thick wire.

## The hot loop

When a transistor of a power stage turns off, its current moves to the other switch within nanoseconds. The inductance
of the way through both switches and their capacitors answers with a voltage on top of the supply. A stage is two
switches in series, one of them perhaps a diode, from a supply to ground or to a shunt of 0.1 ohm at most. Its
capacitors are those between the same two nets no more than 10 mm farther than the nearest one. It is passed over if a
current that stops at once in a loop of 1.5 nH for each millimetre around the stage would bring no transistor to its
limit.

- **Inductance.** So fast a current takes the way of the least magnetic energy. All copper within 3 mm of the parts is
  cut into square cells, 800 in all, joined by flat tapes, and by tubes through vias; the flux that two of them share
  has a closed form [29]. The current with the least energy counts, as the mean of four grids.
- **Parts.** Inside a part the current runs in a sheet at half of its height. That is an estimate. `least_volts` has
  every part as flat as copper.
- **Voltage.** The coil keeps pushing `amps`, the largest current of any run over 1 us. The equations of "Losses" run
  from a gate that is on to the first swing after the channel has shut, the gate pulled to its source through its
  resistor and the resistance of the driver, none if it states none. Without either no voltage is reported.

Strips over a plane come out 2 to 5 % above the closed form [30], squares of strip 1 to 3 % above theirs [31]. The
voltage agrees with ngspice within 0.1 % for 2 to 20 nH and 10 to 40 A. What is assumed inside the parts matters more: a
stage has 5.6 nH on two layers and 1.6 nH with ground 0.21 mm below; flat parts make it 5.3 and 1.1.

Left out are losses in the ringing and inductance that the source shares with the gate, which make it smaller,
inductance inside capacitors, capacitance between layers, and the opposite edge, which rings by the charge of the diode.

## Edges

One line per signal that switched in a run and has a receiver with known thresholds:

- the slowest rise and fall, 30 to 70 % of the supply, over all runs;
- the lowest high level less the highest `vih`, and the lowest `vil` less the highest low level, at the nominal supply.
  Runs in which a receiver's supply fell below 90 % count only if there are no others;
- the time allowed for I2C [11]: 1000 ns up to 100 kHz, 300 ns up to 400 kHz, 120 ns above, at the clock of the bus.
  Other signals have no standard for it.

## Emissions

### The signal

A signal switches between two levels `A` volts apart, `n` times a second (up or down), with edges that take `t`. `A` is
the difference of the extremes in the runs, `n` is counted, `t` is 2.5 times the shorter one of slowest rise and slowest
fall, at least 2.5 ns; if none was timed 5 ns, longer where the driver has to charge a capacitor. I2C counts with twice
its clock. Serial lines send in bursts: they and nets behind their resistors count with at least 10 000 per second. The
envelope of the spectrum, as a receiver 120 kHz wide shows it (effective value), is

    U(f) = A*max(n, 120 kHz)/(sqrt(2)*pi*f) * min(1, 1/(pi*f*t)) * w(n)

`w` is what a quasi-peak detector makes of rare pulses, to about 1 dB [12]: 0 dB from 10 000 a second, -4.6 at 1000,
-12.6 at 100, -26.6 at 10, -38.6 at 2, -41.1 at 1, straight in between on logarithmic scales.

A net without an input gets rate and edges from its neighbour across a resistor, an inductor or a diode, or from the
gate of the transistor that switches it. Behind a resistor `R`, with the capacitance `C` of the net, its edges take
`sqrt(t^2 + (2.2*R*C)^2)`. With a capacitor it moves by no more than `A'/(R*n*C)`, `A'` being that of its neighbour.

The current charges `C`, that of pins, tracks and capacitors, through the resistance `R` of the driver, 25 ohms if the
package does not say, never below 5. The track is a line, `l` long, with waves at `v = c/sqrt(3)`,
`Z = v*(L_track + L)/l` (both below) and `b = 2*pi*f/v`. Where there would be one volt without the inductance, a point
`y` before its end has

    volts(y) = k*(cos(b*y) - Z*2*pi*f*C*sin(b*y))
    amps(y)  = k*(2*pi*f*C*cos(b*y) + sin(b*y)/Z)
    k = sqrt(1 + (2*pi*f*R*C)^2)/sqrt(volts1(l)^2 + R^2*amps1(l)^2),    volts1, amps1: with k = 1

Times `U(f)` this gives `V`, the mean voltage along the track, `D`, its difference between the ends, and `I`, the
largest current. Loads add their largest current, in place of `A` above, to `I`, and what it loses in the inductance to
`D`.

### The loop

Through ground fast currents take the way that encloses the least, in any layer: on cells of 0.5 mm a step costs its
length times its distance from the signal's track. The sum is the area `S`, that of the board if there is no way back.
The field of a small loop, 3 m away, above a floor that reflects [13], is

    E = 2*120*pi^2*(f/c)^2*S*I/(3 m)

Of a track longer than a sixth of the wave only that length counts.

### Cables

Every connector is taken to have a cable, 0.6 to 1.4 m long. One hangs down to the floor, or two lead away from each
other, level: the worse way and the worst length count.

A cable of length `l` is a line of `Zc = 60*(ln(2*l/0.4 mm) - 1)` ohms, `n = 4*l/wave` quarter waves long,
`p = 2*pi*l/wave`. What it radiates is lost in a resistance where its current is largest, `m` being the share of a whole
quarter wave that a short cable has:

    r = 15*(0.577 + ln(2*pi*n)) ohms,    r = 36*m^2 ohms if n < 1

The board of `a` by `b`, `a` being the longer side, is a line with an open end,
`B = (1 + 2*a/b)/(2*a/b)*sqrt(a^2 + b^2)` long [14]: `Xb = Zb/tan(2*pi*B/wave)`, nothing from a quarter wave on, with
`Zb = B/(c*C)` and `C = 41 pF/m * sqrt(a*b)` [23].

- **Between the board and a cable that hangs down** a voltage `X` behind `R` ohms makes, with `m = sin(p)`,

      E = I*sqrt(30*3.28*r)/(3 m)
      I = X/|(r + R)*cos(p) + (Xb*r/Zc)*sin(p) + j*((Zc + R*r/Zc)*sin(p) - Xb*cos(p))|

- **With a ground wire beside it** both wires are a line of `Zo = 217` ohms, 2.5 mm apart, with an open end that drives
  the ground wire [15]. With `q = p + arctan(Zc/Xb)`, `n = 2*q/pi`, `m = cos(q - p) - cos(q)` and `Zc` for a radius of
  1 mm,

      E = X*sqrt(30*3.28*Re(Y))/|cos(p)*(1 + R*Y) + j*sin(p)*(Zo*Y + R/Zo)|/(3 m)
      Y = sin(q)^2/(4*(r - j*Zc*sin(q)*cos(q)))

- **Between two cables that lead away from each other**, with `m = 1 - cos(p)`,

      E = 2*I*sqrt(30*1.64*2*r)/(3 m),    I = X*|sin(p)|/(2*|r - j*Zc*sin(p)*cos(p)|)

A signal that leaves the board drives its cable with `X = U` behind its `R`, beside a ground wire if the connector has
one. Any other reaches all cables through its fields [15], with `R = 0`:

- by its voltage, which lifts the board: `X1 = V*mu0*H/(4*a*b*(L_track + L)/l)`. `H` is the area between the track and
  the ground next to it, each step divided by `sqrt(1 - (1 - 2*gap/W)*(2*s/W)^2)`: `W` is the width of the board across
  the step, `s` its distance from the middle, `gap` the one to the ground;
- by its current, which loses `X2 = D*L/(L_track + L)` between one side of the board and the other. `L`, the inductance
  of the way back, is the sum of `mu0/pi*gap*step/W` over the same root, `gap` from the way back to the track. The track
  has `L_track = mu0/(2*pi)*ln(8*t/w + w/(4*t))` per metre, `w` wide and `t` above the nearest other layer with ground.

A cable that hangs down gets `X1` and the share of `X2` by which its place on the way, 0 at the receiver, 1 at the
driver, differs from the mean of the board; two cables get the share by which their places differ. `X1` and `X2`, and
the fields of cable and loop, add as squares.

Of 200 frequencies between 30 MHz and 1 GHz the report shows the one closest to the limit for homes at 3 m: 40 dBuV/m up
to 230 MHz, 46 up to 960 MHz, 47 above, the stricter one of CISPR 32 class B and 47 CFR 15.109 [16].

### Errors

The estimate is an upper one: it takes the worst length of cable and adds what may cancel. NEC2 [19], a full-wave
program for wires, finds less by so many decibels:

| | mean | smallest | largest |
|---|---|---|---|
| 120 random tracks at resonances of their cables, 55 to 912 MHz | 6.5 | -4.6 | 17.8 |
| 60 random tracks, 30 to 50 MHz | 4.2 | -2.8 | 8.5 |
| a track across a slot in the ground, 7 frequencies | 10.6 | 3.3 | 18.3 |
| a signal that leaves on a single wire, 30 to 1000 MHz | 5.3 | 0.8 | 10.1 |
| the same beside a ground wire, drivers of 25 to 2000 ohms | 3.1 | -0.1 | 7.1 |

- The largest differences belong to frequencies at which the two ways into a cable cancel. None reaches 20 dB, so more
  than that above the limit is an error, less a warning.
- Boards of more than two layers were not compared with it; loop, height and inductance above a plane inside agree with
  their formulas within 8 %.
- A cable that goes on along the floor, or a longer one, may do more between 30 and 45 MHz.
- Edges are known only as slow as the simulation makes them: a driver that switches in 1.2 ns instead of 2.5 ns is 6 dB
  louder above `1/(pi*t)`.
- NEC2 knows neither laminate nor plugs nor the device at the other end of the cable. **No board has been measured in a
  chamber.** The estimate says which of two layouts is quieter; whether a device passes is for the laboratory.

Left out are supplies, switching regulators, clocks inside of chips, resonances of the board, plugs and shields, what
comes in from outside, and every signal of which the runs know nothing.

## What is said about it

`nihilo explain P003` says what to do about a code.

| code | error | warning |
|---|---|---|
| P001 part, board | above `junction` of the part; else above `ambient`: a resistor, capacitor, coil or connector itself, any other part by what the others make without its own heat; above `board-temperature`, else 130 °C | the same with a rise 25 % larger |
| P002 supply | below the `operating` range of a pin, or 10 % lost; in ground, of the lowest supply | 3 % lost, or too little at the least that the regulator promises |
| P003 track, via | 30 K warmer than the board | 10 K, or 30 K if the worst second lasted |
| P004 signal | slower than its standard (I2C falls in 300 ns at most), or a level misses a threshold | 80 % of that time, or less than 10 % of the supply to the threshold |
| P005 emissions | 20 dB above the limit | above it |
| P006 air in the enclosure [41] | PLA 57, PETG 69, ABS 87, ASA 100 °C | 10 K less |
| P007 sensor for the room | | 1 K warmer than it |
| P008 measured current | 10 % wrong | 1 % wrong |
| P009 transistor | above its rating with flat parts | the same by the estimate, or no capacitor beside the stage |
| P010 heat sink | parts or leads where it should lie | |
| P011 more than 30 V between nets | closer than IPC-2221B [33] allows for the least voltage | closer than 0.3 mm under the mask or 0.65 mm between pads, or than it allows for the largest |
| P012 contact | above `max` over a scenario, or `peak-amps` in a second | above `max` in a second, or its contact is `assumed` |
| P013 current that the source states | | no scenario brings half of it: all else is judged for less |
| P015 own heat | | above `ambient` inside, where the package names no `junction` |
| P016 moving air | | a load that needs the `air` of its scenario, and none in which it stops |
| P018 a line that swings | | switches an input twice or more than was meant before it comes to rest |
| P014 supply of the `harness` | | touches no contact: P002 and P003 have not judged its net |

- P003 takes a track so wide that all current of the net makes the density found, which errs to the warm side. Where
  that alarms, the board is solved once more with the currents of all nets and no other heat (`warmed`), and the smaller
  number counts: 3 A in 0.6 mm are 36 K on bare laminate, 25 K over ground on the other side.
- P011 takes columns B1, B4 and A6. The voltage between two nets was at least `max(|max a - max b|, |min a - min b|)`
  and at most the difference of the farthest extremes. Distances along walls of holes and around the edge are not
  judged.
- The placer keeps 10 mm between regulators or transistors and what feels heat, an estimate: copper spreads the heat of
  a small part over about as much.

## Measurements of others

| what | measured | computed |
|---|---|---|
| film to solder joint, 0402, 0603, 0805, 1206 [7] | 90, 63, 38, 32 K/W | 96, 60, 43, 30 |
| film to air, 0603, 1206; solder of the 0603 at 0.2 W [7] | 250, 157 K/W; 40 K | 224, 182; 33 |
| AO3400A on a square inch of 2 oz copper after 10 s and for good [3] | 70 and 100, at most 125 K/W | 77 and 118 |
| BSC014N06NS, die pad with 0.8 K/W, on 6 cm2 of 70 um [32] | at most 50 K/W | 51 |
| TO-252 on 19 boards, 49 to 1200 mm2 of 70 um on top, 0 to 36 vias, up to 5505 mm2 below [39] | 30 to 131 K/W | 28 to 135, -8 to +22 % off |
| three of them after 10 and 100 s of 1 W | 17, 14, 14; 43, 26, 23 K | 21, 16, 17; 52, 30, 23 |
| a bare land of 49 mm2 after 10 and 100 s: the body stores heat | 33, 98 K | 61, 122 |
| AMS1117 with 15 K/W inside, on six boards [40] | 55, 55, 65, 80, 60, 65 K/W | 58, 59, 72, 91, 72, 74 |
| DRV8323H, DRV8313, TPS62130, LMR16030, vias to a plane [35] | 32.1, 31.1, 45, 42.5 K/W | 29.7, 29.0, 44.4, 37.2 |
| CDCM6208, die pad with 1.06 K/W, 36 vias to a plane, air of 0.76, 1.27 and 2.54 m/s [43] | 21.8, 19.5, 17.7 K/W | 19.7, 18.9, 18.0 |
| the same in still air | 30.3 K/W | 23.3 |
| tracks of 0.25, 0.5, 1 and 2 mm with the current for 20 K of IPC-2152 [21]; of IPC-2221 [17] | 20 K | 17.4, 17.3, 16.7, 16.1; 15.1, 18.5, 22.1, 26.3 |
| tracks of 64 um, 0.69 mm with 4.75 and 6.65 A, 5.1 mm with 4.75 and 8.55 A [36] | 41, 89, 5.5, 15.5 K | 54, 120, 4.4, 14.2 |
| their vias of 0.25 mm, above the track | -1.5, -5, 1, 4 K | 2.0, 3.9, 2.0, 6.5 |
| 2.5, 5 and 44 mm with 5, 10 and 50 A [38] | 8 to 9.5, 10 to 20, 21 K | 12.1, 20.3, 27.2 |
| 0.38 mm of 17.5 um with 6 A until it is gone [37] | 2.75 s | 1.0 |
| board of 100 x 62 mm in half of a closed housing, 3.83 W [20] | 30 K | 35.6 |
| the same upright in the open, 5.55 W [20] | 30 K | within 10 % |
| air inside to room, plastic and metal cabinets [22] | 3.5 to 5.5 W/m2K | 4.9, 5.3 |

## Sources

1. Azar, Graebner, SEMI-THERM XII, 1996.
2. JLCPCB, capabilities, average hole plating.
3. Alpha & Omega Semiconductor, AO3400A.
4. Diodes Incorporated, AP2112.
5. SMF5.0A, maker in the registry.
6. Sensirion, SHT4x.
7. Vishay, document 28844, 2011.
8. Culham, Yovanovich, Lee, IEEE Trans. CPMT-A 18(3), 1995, equations 1 to 5.
9. Hollands, Unny, Raithby, Konicek, J. Heat Transfer 98, 1976.
10. IEC 60028.
11. NXP, UM10204.
12. CISPR 16-1-1, bands C and D, after what is published of it.
13. Paul, "Introduction to Electromagnetic Compatibility", 2nd ed., 2006, section 8.1.
14. Zhu, Hubing, Clemson University CVEL-13-045, 2013, equations 29 to 34.
15. Zhu, Hubing, CVEL-13-051, 2013; Su, Hubing, IEEE Trans. EMC 53(1), 2011; Leone, IEEE Trans. EMC 43(4), 2001.
16. 47 CFR 15.109(a); CISPR 32 class B.
17. IPC-2221, conductors on outer layers.
18. Peaceman, SPE Journal, June 1983.
19. Burke, Poggio, NEC, 1981; PyNEC 2.4.1.
20. Phoenix Contact, housing 1019723.
21. IPC-2152, chart for tracks in general, after a fit published by smps.us.
22. Rittal, AutomationDirect, heat of cabinets.
23. Finch, "Electrical capacitance", 2014, a note to OEIS A249205.
24. Stauffacher, General Electric Review 31(6), 1928.
25. Gustafsson, McBain, scikit-fem, JOSS 5(52), 2020.
26. ngspice, https://ngspice.sourceforge.io.
27. JLCPCB, JLC04161H-7628 and JLC06161H-7628, for 1.6 mm. Another thickness goes to the laminate in the middle, which
    is a guess.
28. Cohn, IRE Trans. MTT-2(2), 1954.
29. Hoer, Love, J. Research NBS 69C(2), 1965, without thickness.
30. Hammerstad, Jensen, IEEE MTT-S, 1980, without laminate.
31. Grover, "Inductance Calculations", 1946.
32. Infineon, BSC014N06NS; board of 40 x 40 x 1.5 mm.
33. IPC-2221B, table 6-1, as Altair prints it in the help of PollEx.
34. maxon, EC 45 flat, 50 W, articles 339285, 251601, 339286, 339287.
35. Texas Instruments, SLVSDJ3, SLVSBA5, SLVSAG7, SNVSAH9; the board of JESD51-7 after SPRA953D, table 3-1.
36. Brooks, Adam, "Thermal modeling", Printed Circuit Design & Fab, February 2016; a room of 25 °C is assumed.
37. Brooks, Adam, "How do traces fuse/melt", Signal Integrity Journal, article 1704.
38. Texas Instruments, SBOA533A: tracks ordered with 35 um, measured with 62, 62 and 42.
39. ROHM, 64AN140E, 2022, boards of 76 x 114 mm; 3 K/W are taken inside the part, as its curves suggest.
40. Advanced Monolithic Systems, DS1117, table 1.
41. Bambu Lab, filament guide, bending under 0.45 MPa; other makers differ by several degrees.
42. Incropera, DeWitt, "Fundamentals of Heat and Mass Transfer", chapter 7, parallel flow over a flat plate, and chapter 9, combined free and
    forced convection.
43. Texas Instruments, SCAS931G, tables 6.4 to 6.7; the board of [35].
