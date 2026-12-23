# Heat, copper, edges, emissions

What `nihilo-physics` computes about a finished board, by which equations, and how far
the results can be trusted. Everything is steady: what lasts, not what happens in the
first second. Nothing here is a full field solver. Where a model is coarse it errs to
the side that warns too early, and the direction is stated.

Lengths in formulas are metres, temperatures kelvin, unless a unit is given.

## Heat

### What is solved

The board is a plate of laminate with a layer of copper on either side. Heat enters at
the pads of the parts, spreads through copper and laminate, passes from side to side
through laminate and plated holes, and leaves through the surfaces.

- **Laminate**: the outline of the board with its round corners, without the holes that are
  not plated, as thick as the board. Conducts 0.81 W/mK along the board and 0.29 W/mK across
  it [1].
- **Copper**: pads, tracks, vias and areas of all nets, joined where they touch, `copper`
  thick, 385 W/mK. A pad with a hole is copper all over; the hole is filled anyway.
- **Plated holes** join the copper of both sides: a tube of copper 18 um thick [2] outside the
  finished drill, as long as the board is thick. The hole of a pad for a lead is filled with
  solder, 50 W/mK; a via is hollow.
- **Parts**: the watts of a part enter its inside, the junction. From there a resistance
  `R` leads to the copper under its pads, spread over them by area: a square metre of
  pad takes its share of `1/R` and sees the temperature of the copper below it. So

      junction = mean over the pads of the board's temperature + watts x R

- **Raised parts**: a body at least 0.5 mm above the board on leads, a display module for
  instance, is a node of its own. Leads of brass, 110 W/mK, join it with its pads: as long as the
  gap, each half as large in section as width times height of its drill. Its top and sides give heat
  to the air. Below it the board does not see the air but a gap, and across it the body.
- A part without a pad gives its heat to the air alone.

### From junction to board

Datasheets of small packages state `theta-ja`, junction to air, measured on some board, and
it contains that board. Where both numbers are published, the part between the chip and the
pads or leads makes up

| part | junction to air | to lead, board or case | share |
|---|---|---|---|
| AO3400A, SOT-23, on a square inch of 2 oz copper, typical [3] | 100 | 63 | 0.63 |
| the same, largest | 125 | 80 | 0.64 |
| AP2112K, SOT-25, no heatsink [4] | 184 | 96 | 0.52 |
| SMF5.0A, SOD-123FL [5] | 220 | 100 | 0.45 |
| SHT40, DFN-4 [6] | 297 | 193 | 0.65 |

Packages with a tab or an exposed pad lie far lower, at 0.2 to 0.3. We take
`R = 0.6 theta-ja` for all of them: right for small packages, too hot for those with a tab. For
parts that state nothing, `R` falls with the size of the body, `A` in mm2:

- resistors, capacitors, inductors: `68 / sqrt(A)` K/W. Vishay [7] measured 90, 63, 38 and
  32 K/W between film and solder joint of 0402, 0603, 0805 and 1206; the formula gives 96, 60, 43
  and 30.
- anything else: `340 / sqrt(A)` K/W, a moulded package without a die pad.

A package that states the resistance to the board would be better than any of this.

### Air

- **In the open** the board lies flat with nothing near it. Every point of its surface, the
  narrow sides included, loses `h (T - room)`, with `h` taken at the temperature right there:

      h = h_convection + 0.9 sigma (T^2 + room^2)(T + room)
      h_convection = k / L (S + F G Ra^(1/4)),    L = sqrt(surface of the board)

  This is the correlation of Culham, Yovanovich and Lee for cuboids [8] with
  `S = (3.192 + 1.868 x^0.76) / sqrt(1 + 1.189 x)`, `x = height / sqrt(width depth)`,
  `F = 0.670 / (1 + (0.5/Pr)^(9/16))^(4/9)`,
  `G = 2^(1/8) (height (width + depth)^2 / (width depth + height (width + depth))^1.5)^(1/4)`, all
  for the board lying down, height being its thickness. Air at the mean temperature `T_f` of
  surface and room, in kelvin: `k = 0.0263 (T_f/300)^0.86`,
  `nu = 1.589e-5 (T_f/300)^1.77`, `alpha = 2.25e-5 (T_f/300)^1.85`, `Pr = 0.71`,
  `Ra = 9.81 (T - room) L^3 / (T_f nu alpha)`.
- **Raised bodies** use the same law with their own size.
- **A gap** of thickness `s` passes `k/s` and more once warm air below begins to turn over [9]:
  `Nu = 1 + 1.44 [1 - 1708/Ra]+ + [(Ra/5830)^(1/3) - 1]+` with `s` as the length in `Ra`, and only
  when the lower side is the warmer one. Radiation across it: `sigma/(2/0.9 - 1)` in place of
  `0.9 sigma`.

### In an enclosure

Air and walls are three nodes: the air inside, the inner face of lid and sides, their outer face.

- The device stands on something: its floor passes no heat, and neither does the solder side of
  the board, which faces it.
- The air between board and lid is one layer as in "a gap", `s` being the height from the board to
  the lid, with the mean temperature of the board's upper laminate below and the inner wall
  above. Every surface in there passes twice the coefficient of that layer to the node
  of the air: the upper side of the board, raised bodies, and the inside of the lid and of the
  sides down to the board.
- Surfaces of the board and of raised bodies also radiate to the inner wall, as across a gap.
- The narrow side of the board sees the wall across `gap`.
- The walls conduct over the outside of lid and all four sides, through `wall`: PLA 0.13, ABS
  and ASA 0.17, PETG and PC 0.20, nylon 0.25, aluminium 150 W/mK, unknown plastics 0.15.
- Outside, lid and sides lose heat to the room by the law for a cuboid with the outer size, at one
  temperature.

### How it is solved

Square cells of 1 mm in the report, computed on cells of half that size, with three layers of laminate at
1.6 mm (two to eight, about 0.52 mm each) and nodes on their faces. Boards over 150 cm2 get larger cells, so that
a side has no more than 60 000 of them. A cell may hold several pieces of copper that do not touch, cut
along its lines exactly: between two cells a piece conducts by the length on which it crosses the line, so a
straight track of any width and direction has its exact resistance.

Copper in the middle of an area is as warm as the laminate below. At its rim heat crowds within less
than a cell, so there a resistance joins the two that gives the field further away its exact size. Let `c` be the
side of a cell, `s` the thickness of a layer, `a` the area and `r` the rim of a piece of copper within a cell.

- **The edge of an area**, a piece that touches one without a rim. On this grid a half-plane of copper without
  such a resistance acts as if it ended `1/4 + q/(2 (1 - q))` cells beyond its last node, with
  `q + 1/q = 2 + 4/g`, `g = (0.81/0.29)(s/c)^2`: the solution of Wiener and Hopf for the equations of the grid.
  `g = 3` makes that half a cell, so that copper which covers whole cells ends where it should; this is
  why layers have the thickness they have. A piece that covers part of its cell conducts, in W/K,

      0.81 s/(2 sqrt q) x b/(1 - b),   x = r/c,   b = a/c^2 + x (1/4 - q/(2 (1 - q)))

  which moves the end to its place; from `b = 1` on the joint is as good as perfect.
- **Narrow copper.** A strip of width `w` on a half-space is as good as a wire of radius `w/4`, a node of a grid
  as good as one of 0.14 times the diagonal of its mesh [18], lengths across the board stretched by
  `sqrt(0.81/0.29)`; let this diagonal be `m`. What lies between the two radii joins copper and laminate:

      pi sqrt(0.81 x 0.29) (r/2) / ln(0.56 m c/a)

The coefficients of the surfaces are adapted to the temperatures until less than 1e-4 of the heat goes astray.
`imbalance` is the share of the heat that the room does not receive.

The report shows the warmer side of every cell, and the temperature of the air where there
is no board.

### Errors

{{heat}}

### Left out

Solder mask and silkscreen, heat that leaves through cables, screws and the floor, the breeze of a
fan, the sun, neighbours of the device; heat that runs directly from the body of a part into the
air or, under it, into the board; the time it takes. All but the sun and the neighbours make the result too hot.

## Voltage lost in copper

### What is solved

For each supply net and for ground: the potential `V` in its copper on both sides, where
`div(t grad V) = 0` apart from the contacts, with

- the resistivity of annealed copper, `1.724e-8 (1 + 3.93e-3 (T - 20 C))` ohm metres [10], at the
  highest temperature of the room that the design states;
- pads of pins that carry a current and rims of plated holes as contacts of one potential each: the
  pad with its solder on it, the hole with the outside of its plating;
- holes as resistances `rho thickness / (pi (drill + 18 um) 18 um)` between the rims on either side;
- pins that take a current out of the net at their pads. The pins that feed it are held at one voltage.

`worst_volts` is the highest voltage at a feeding pin less that at the pin that gets the least.
A pin that no copper connects with a source loses the whole supply. Pins feed a net when their
current is negative; if there is none, the output of a regulator does, or the connector by which
power comes in.

`amps_per_mm` is the largest current per width of copper, averaged over squares of 0.5 mm,
at least 1 mm away from the pads and 0.5 mm from the holes at which currents enter: right at a pad
the current has not spread yet, and the pad itself takes care of its heat. A net without such a place reports the largest one
beside its contacts.

Cells of 0.2 mm, cut as above, no more than 200 000 per side.

### Errors

{{copper}}

### Left out

Resistance of solder and pins, foil that is thinner than ordered or less pure than annealed
copper, and copper that is warmer than the room, 0.4 % per kelvin. All of them make the true loss
larger than the computed one.

## Edges

One line per signal that switched in a run and has a receiver with known thresholds:

- the slowest rise and fall, 30 to 70 % of the supply, over all runs;
- the lowest high level less the highest `vih` of its receivers, and the lowest `vil` less the highest low
  level, thresholds at the nominal supply. Runs in which a receiver's supply fell below 90 % after it
  had settled count only if there are no others: levels sink with the supply.
- the time allowed: for I2C by UM10204 [11], 1000 ns up to 100 kHz, 300 ns up to 400 kHz, 120 ns above, at the
  clock of the bus. Nothing for other signals; there is no standard for them.

A receiver is a pin that tells high from low and is not configured as an output or as an analog
input. The numbers are as good as the simulation they come from.

## Emissions

### The signal

A signal switches between two levels `A` volts apart, `n` times a second (up or down), with edges that take
`t` from one level to the other. `A` is the difference of the extremes in the runs; `t` is 2.5 times
the shorter one of the slowest rise and the slowest fall (they are timed from 30 to
70 %), at least 2.5 ns, 5 ns if none was timed; `n` is counted. I2C counts with twice its clock, serial
lines with at least 10 000 per second, because they send in bursts. The envelope of the spectrum, as a
receiver 120 kHz wide shows it (effective value):

    U(f) = A max(n, 120 kHz) / (sqrt(2) pi f) min(1, 1/(pi f t)) w(n)

`w` is what a quasi-peak detector makes of rare pulses, from CISPR 16-1-1 [12]: 0 dB from 10 000 a
second, -4.6 dB at 1000, -12.6 dB at 100, -26.6 dB at 10, -41.1 dB at 1, straight lines
in between on logarithmic scales.

A net without an input is not counted in the runs. It gets rate and edges from its neighbour across a
resistor, an inductor or a diode, or from the gate of the transistor that switches it; behind a resistor
`R` its edges lengthen to `sqrt(t^2 + (2.2 R C)^2)`.

The current charges the capacitance `C` of the pins, tracks and capacitors of the net, by way of the
resistance `R` between them and the driver (25 ohms if the package does not say, never below 5). The
simulation knows both, but not that the loop has an inductance: up to its resonance this makes current and
voltage larger, above it smaller. So the track is a line, `l` long, on which waves run at `v = c/sqrt(3)`,
with `Z = v (L_track + L)/l` (both inductances are explained below) and `b = 2 pi f/v`. Where there
would be one volt without the inductance, a point `y` before the end of the line has

    volts(y) = k (cos(b y) - Z 2 pi f C sin(b y))
    amps(y)  = k (2 pi f C cos(b y) + sin(b y)/Z)
    k = sqrt(1 + (2 pi f R C)^2) / sqrt(volts1(l)^2 + R^2 amps1(l)^2)        volts1, amps1: with k = 1

Times `U(f)` this gives three numbers: `V`, the mean of the voltage along the track, `D`, its difference
between the ends, and `I`, the largest current. The loads add their largest current, in place of `A` in the formula
above, to `I`, and the voltage that it loses in the inductance to `D`.

### The loop

The current returns through ground: tracks, vias and areas on both sides. Of all ways from the ground pin of the
receiver to that of the driver, fast currents take the one that encloses the least. We look
for it on cells of 0.5 mm: a step of the way costs its length times its distance from the
signal's track, across the board included. The sum is the area `S`. Without a way back it is
the area of the board. The field of a small loop, 3 m away, above a floor that reflects [13]:

    E = 2 x 120 pi^2 (f/c)^2 S I / 3 m

Of a track longer than a sixth of the wave only that length counts.

### Cables

Every connector is taken to have a cable of 1 m that hangs down to the floor. At its largest current a wire
above a floor has the resistance `Rn = 15 (0.577 + ln(2 pi n))` ohms when it is `n` quarter waves long: 36 ohms for
one, 75 for the 13 that fit at 1 GHz. We take `n = 4 f 1 m/c`, at least 1. Cable and board are the two halves of the
antenna, and as long as they are short they work the worse. A voltage `X` between them makes

    E = F X / (R + Z),   Z = Rn / (sin(2 pi l/wave) sin(2 pi 1 m/wave)),   l = (1 + 2a/b)/(2a/b) sqrt(a^2 + b^2)

on a board of `a` by `b`, `a` being the longer side, each sine being 1 from a quarter wave on [14]. `F` is the field
three metres away for each ampere of the largest current: `20 x 2/sin(sqrt 2) = 40.5 V/m` for a cable of up to half
a wave [14]. The lobes of longer ones rise along the cable and pass above an antenna that is never higher than 4 m;
what reaches it is no more than 18 V/m for each ampere. We take `60/3 m = 20 V/m` from a whole wave on, and
`1/f` in between.

- **A signal that leaves the board** drives its cable against the board, `X = U` with `R` as above. But whatever the
  cable does, a driver behind `R` delivers no more than `U^2/4R`, and a quarter wave above a floor concentrates this
  3.28 times: `E` is at most `U sqrt(30 x 3.28/4R) / 3 m`. With a ground wire beside it the signal takes that
  limit: the far end may be open, and at some length such a pair is in resonance and passes on nearly all of it.
- **Any other signal** reaches the cables of the board through its fields [15], with `R = 0`:
  - *by its voltage*. The charge of the track faces the same amount on the board and lifts the whole board by
    the voltage that lies between a charged plate and the place of the track:
    `X = V mu0 H / (4 a b (L_track + L)/l)`. `H` is the area between the track and the ground next to it. It
    counts more towards the edge, where the charge of a plate gathers: each step divided by
    `sqrt(1 - (1 - 2 gap/W)(2 s/W)^2)`, `W` being the width of the board across the step, `s` its distance from
    the middle and `gap` the one to the ground.
  - *by its current*. The way back through a ground of limited width has the inductance `L`, the sum
    of `mu0/pi x gap x step/W` over the same root, `gap` now from the way back to the track. Its part of what the loop loses, `D L/(L_track + L)`, lies
    between one side of the board and the other. A cable sees of it the share by which its own place on the way,
    0 at the receiver, 1 at the driver, differs from the mean of the board. Two cables are driven against each other
    with the difference of their places, and each is the other's second half in place of the board. The
    largest counts.

  `L_track = mu0/(2 pi) ln(8 t/w + w/(4 t))` per metre for a track of width `w` on a board of thickness `t`.

Both ways into the cable are added, whatever their phase; cable and loop, which radiate with different
polarization, are added as squares. Of 200 frequencies between 30 MHz and 1 GHz
the report shows the one that is closest to the limit, for homes, at 3 m: 40 dBuV/m up to 230 MHz, 46 up to
960 MHz, 47 above, the stricter one of CISPR 32 class B and 47 CFR 15.109 [16].

### Errors

{{emissions}}

### Left out

Supplies, switching regulators, clocks inside of chips, resonances of the board and of its areas, plugs and shields,
what comes in from outside. A signal of which the runs know nothing is not in the list.

## What is said about it

An error means that a limit is broken, a warning that it is close.

| code | error | warning |
|---|---|---|
| P001 | a part is hotter than its `junction`, or than its `ambient` if it states no junction; the board is hotter than `board-temperature`, or 130 C if the source sets none | the same with a rise over the room that is 25 % larger |
| P002 | a pin gets less than its `operating` range asks for, losses in ground included, or copper loses more than 10 % of the supply | more than 3 % |
| P003 | the densest copper would get more than 30 K warmer than the board, by IPC-2221 [17] | more than 10 K |
| P004 | an edge takes longer than its standard allows (I2C may fall in 300 ns at most), or a level misses a threshold | more than 80 % of the time, or less than 10 % of the supply between level and threshold |
| P005 | the estimate is more than 15 dB above the limit | it is above the limit |

- P002 for ground counts in shares of the lowest supply.
- P003: `rise = (I / (0.048 a^0.725))^(1/0.44)`, `a` being the cross-section in square mils of a track so wide that all of
  the net's current makes the reported density in it. A branch that carries less is narrower and
  gets less warm, so this errs to the safe side.
- P005: the estimate is an upper one, see its errors. Between the limit and 15 dB above it a device may well pass;
  above, no error of the method excuses it.

## What the referees found

{{referees}}

## Sources

1. K. Azar, J. E. Graebner, "Experimental determination of thermal conductivity of printed wiring boards",
   SEMI-THERM XII, 1996.
2. JLCPCB, "PCB manufacturing & assembly capabilities", average hole plating 18 um, looked up 2026-12-23.
3. Alpha & Omega Semiconductor, AO3400A datasheet.
4. Diodes Incorporated, AP2112 datasheet.
5. SMF5.0A datasheet of the maker named in the registry.
6. Sensirion, SHT4x datasheet.
7. Vishay, document 28844, "Thermal management in surface-mounted resistor applications", 2011.
8. J. R. Culham, M. M. Yovanovich, S. Lee, "Thermal modeling of isothermal cuboids and rectangular heat sinks
   cooled by natural convection", IEEE Trans. CPMT-A 18(3), 1995, equations 1 to 5.
9. K. G. T. Hollands, T. E. Unny, G. D. Raithby, L. Konicek, "Free convective heat transfer across inclined air
   layers", J. Heat Transfer 98, 1976.
10. IEC 60028, resistance of annealed copper.
11. NXP, UM10204, "I2C-bus specification and user manual".
12. CISPR 16-1-1, response of quasi-peak receivers to pulses, bands C and D.
13. C. R. Paul, "Introduction to Electromagnetic Compatibility", 2nd ed., 2006, section 8.1.
14. C. Zhu, T. Hubing, "Maximum Radiated Emission Calculator: I/O Coupling Algorithm", Clemson University
    CVEL-13-045, 2013, equations 29 to 34, after S. Deng, T. Hubing, D. Beetner, IEEE Trans. EMC 50(1), 2008.
15. C. Zhu, T. Hubing, "Maximum Radiated Emission Calculator: Common-mode EMI Algorithm", CVEL-13-051, 2013, after
    C. Su, T. Hubing, "Imbalance difference model for common-mode radiation from printed circuit boards", IEEE Trans.
    EMC 53(1), 2011, and M. Leone, IEEE Trans. EMC 43(4), 2001.
16. 47 CFR 15.109(a): 100, 150, 200 and 500 uV/m from 30, 88, 216 and 960 MHz. CISPR 32 class B: 40 and
    47 dBuV/m from 30 and 230 MHz.
17. IPC-2221, generic standard on printed board design, conductors on outer layers.
18. D. W. Peaceman, "Interpretation of well-block pressures in numerical reservoir simulation with nonsquare grid blocks and
    anisotropic permeability", SPE Journal, June 1983.
