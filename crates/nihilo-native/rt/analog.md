# Circuit equations

What the generated solvers compute, and what the ngspice netlists used as referee
in the tests contain. Voltages are against ground; `T` is the ambient of the
device in °C; `Vt = 25.69 mV` (25 °C) everywhere, because the temperature
coefficients below already carry the temperature dependence.

`sp(u) = max(u, 0) + ln(1 + exp(-|u|))` is `ln(1 + exp u)` without overflow.
Resistances (`ohms`, `rs`, `rbv`, `body_rs`, `ron`, `out_ohms`, `dropout_ohms`,
those of supplies and injections) are never below 10 µΩ, the drive and pull
resistances of pins never below 1 mΩ. The netlists take at least 1 mΩ for all of them.

## Elements

**resistor** `i = (va - vb) / R`, `R = ohms (1 + tc (T - 25))`.

**capacitor** `dq/dt = i`, `va - vb = vc + esr · i`, with

```
q = farads · vc                             v_half = 0
  = farads · (floor · vc + (1 - floor) · v_half · atan(vc / v_half))     otherwise
```

Ceramic capacitors lose capacitance under bias, `C = farads (floor + (1 - floor) / (1 + (vc/v_half)²))`:
`v_half` is the voltage at which half of what can go has gone, `floor` the share that stays at any
voltage. Without a floor a capacitor that is charged through an inductance rings to several times
what is measured, for it takes hardly any charge above its rated voltage.

**inductor** `henries · di/dt = va - vb - dcr · i`.

**diode** (anode a, cathode k, `v = va - vk`)

```
i  = Is (exp((v - rs i) / (n Vt)) - 1) - Ibr + cj dv/dt
Is = is · exp(-tc_v (T - 25) / (n Vt))
Ibr = 0                              if bv = 0
    = s/rbv · sp((-v - bv)/s)        otherwise, s = 50 mV
```

The equation with `rs` has the closed solution
`i = n Vt/rs · ω(ln(Is rs/(n Vt)) + (v + Is rs)/(n Vt)) - Is` with the Wright omega
function, so a diode costs no extra node and never overflows.

**nmos** (d, g, s). With `vds < 0` drain and source trade places.

```
vov = 2ν sp((vgs - vto) / 2ν),  ν = 39 mV                smooth turn-on
g   = kp (vov - vds/2)(1 + lambda vds)                   vds < vov
    = kp/2 · vov² (1 + lambda vds) / vds                 vds ≥ vov
id  = g vds / (1 + rds g)
```

plus `cgs`, `cgd`, `cds` and a body diode from source to drain (`body_is`,
`body_n`, `body_rs`). **pmos** is the mirror image: all voltages and currents
change sign, `vto` is given as a positive number for a normally-off part, and the
body diode runs from drain to source.

**ldo** (in, out, gnd, en)

```
target = ramp · (volts + line (vin - volts))
io     = max(0, min((target - vout)/out_ohms, (vin - dropout_volts - vout)/dropout_ohms, most,
                    limit · (vin - 0.5 V) / (wakes - 0.5 V)  with iq above 0))
wakes  = clamp(0.9 en_volts, 0.55 V, 1 V)                       en_volts = 0: 0.9 V
iin    = io + iq · clamp(2 vin / 1 V - 1, 0, 1)
most   = limit                                                  short = 0
       = short + (limit - short) · clamp(vout / volts, 0, 1)    otherwise
```

`short` is the current into a shorted output of a regulator that folds back.

`ramp` rises linearly from 0 to 1 in `soft_start` seconds while enabled and is 0
otherwise. Enabled means `ven > en_volts` or, where that is 0, `vin > 1 V`, with 10 %
hysteresis. Up to 0.5 V no chip that lives on its input conducts, whatever its enable pin says, and it can give its limit
from where one whose enable pin hangs at its input is on: so the 0.2 V of a meter see none, and one whose lost supply is fed through the diode of its enable pin stands still.
Corners are rounded by at most 1 mA; `io` is below 1 µA at `vout ≥ target`. The
loop itself is ideal: no load-step undershoot beyond `out_ohms`, no thermal
shutdown.

**switch** a resistor of `ron` when `closed ≥ 0.5`, else `roff`. With `limit` above 0, as a load switch has it, no more than that
flows in either direction, and what is over stays as a voltage across it. The corner is not rounded.
With `arc` above 0, as the contact of a relay has it, opening with more than 0.4 A draws an arc: beyond ± `V` the current
is `20 S · (|v| - V)`, up to `V` that of `roff`, with `V = 12 V + (arc - 12 V) · min(t / 1 ms, 1)`, or `arc` if that is less,
`t` after the contact opened. It is out at the first step after 1 µs that ends with less than 0.4 A, or when the contact closes.
What it burns is heat of the contact. A supply that is stronger than `arc` keeps it for ever.

**supply** `i = (volts - (vp - vm)) / ohms`, sourcing or sinking.

**load** `i = amps · clamp(2 (vp - vm) / volts_min - 1, 0, 1)`: nothing up to half of `volts_min`.

**battery** `i = (u(share) - w - (vp - vm)) / ohms` out of `plus`, with

```
share = charge - used / coulombs      d used/dt = i
c1 dw/dt = i - w / r1
```

`u` goes in straight lines through `v0` to `v100`, and from `v0` at a share of 0 to nothing at
-0.01. With `charging < 0.5` no current flows into it. While its cluster rests the charge goes on
falling with the last current, and after 0.1 mV the cluster takes a step again.

**opamp**, **sense** An inner voltage `x` above vee, and behind it the resistance of the output:

```
dx/dt = 2 pi gbw · (vp - vm + vos) + 2 pi gbw / gain · (r - x)     at most slew either way
low <= x <= (vcc - vee) - high
iout  = (x - (vout - vee)) / ohms                                   at most amps either way
```

`r` is `vref - vee` for a `sense` and half of the supply for an `opamp`. What leaves the output comes
from vcc, what enters it goes to vee. `iq`, and `ib` into each input, fade out below 1 V as for a load.
Between two rounds the iteration stops at the first bend on its way.

**npn** Transport model of Gummel and Poon without high injection, over the inner base voltage `u`:

```
Is = is · exp(-tc_v (T - 25) / Vt)
f  = Is · (exp((u - ve) / Vt) - 1)          r = Is · (exp((u - vc) / Vt) - 1)
ic = (f - r) · (1 - (u - vc) / vaf) - r/br  ib = f/bf + r/br    u = vb - rb · ib
```

`ib` is one exponential of `u`, so the omega function solves it in closed form. `rb` is at least
0.1 ohm. `cbe` and `cbc` go from the outer base. **pnp** is the mirror image.

**bridge** Each switch is its resistance, with a diode beside it that has `vf` at 1 A and the
resistance of the switch in series. With `on < 0.5` only the diodes are left. The high side is closed for
the share `duty` around the middle of each period, periods are counted from time 0, and whoever
closes waits `dead` longer than the other needs to open. New values count from the next period.

In `Fast` a bridge from whose middle a coil or a motor leads on, directly or through resistors,
does not switch. With `D = duty`, `d = dead · hertz`, current `i` out of the middle and `x`
between high and low:

```
high = max(0, D - d)    low = max(0, 1 - D - d)    open = 1 - high - low
vm   = high · x - (high · ron_high + low · ron_low) · i + open/2 · (e(i - r) + e(i + r))
e(i) = -rise(i)             i ≥ s · z            the lower diode conducts
     = x + rise(-i)         i ≤ -s · (1 - z)     the upper one does
       and straight lines from both to e(0) = z · x
s    = change of the current within `dead` for the voltage x
```

`r` is half of the ripple: both switches are open once at its lowest and once at its highest
point. If the diode takes the current to zero before the next switch closes, the middle floats
where the coil has no voltage, at the share `z`. The current of the supply follows from the energy: what
the middle gets and what the resistances lose, `r²/3` for the ripple included.

A converter without a low side of its own needs a diode on the board. Its package gives `low` of the bridge a net of its
own, held at the volts of such a diode by a `supply` of the package. Where a diode leads from ground to the middle (either
behind up to 1 ohm), one with its parameters takes the place of that supply, and its current and heat count as those of the
one on the board. Through it flows `low · i`, the mean of what the real one carries, so it has `low · is` and `rs / low`:
its voltage is that of the real one at `i`, and the product the mean of its heat. The real one is charged once only, and
blocks what the middle has while the high side is closed. With `on < 0.5` a wire takes its place, and in `Exact`, where
`low` never closes, it carries nothing.

Bridges on one coil or motor take ripple from each other. They are the arms of a star with `n`
arms (a coil has two, each with half of it):
`r = x / (L · hertz) · (g(D,D) - Σ g(D,Dj) / n)` with `g(a,b) = min(a,b)/2 - a·b/2`.
What the motor induces is left out of that. All of them are taken to have the same `hertz`.

Within a round the current goes no further than to the next bend of `vm(i)`, which falls
everywhere. Without that two rounds can send each other from one side of a steep piece to the other.

**pair** Two n-channel transistors whose driver says how they switch (`nh_half_bridge()`), and at whose shunt nobody else measures, become such
a bridge as well, whose switches, edges and diodes are those of the transistors. The gates stay low
and the capacitances at the middle are left out of the circuit; what they do is part of the edges.
For each edge, with `I` the current at that edge out of the ripple (`i - r` or `i + r`), positive if
the diode of the other one has to give it back, and the gates driven with `gives` and `takes`:

```
begins, ends   gate from its driver's voltage to vto, or from the top to vto
I > 0          takes over in   t1 = (cgs + cgd) · sqrt(2 I / kp') / gives,   falls in t2 = cgd · x / gives
               heat            x · I · (t1/3 + t2/2 + t3) + C · x² / 2       t3: the current that moves C
               the diode       conducts for gap + begins + t1 - ends
I < 0          fades in t1 with `takes`, then the coil moves the middle by itself: in C · x / |I|, or as
               fast as the gate lets it, cgd · x / takes; what is left of the way is hard
```

`C` is cds + cgd of both, `kp'` contains lambda. The middle has the voltage of the share of the
period for which it is high, less what the channels, the shunt and the diodes take. New shares
count at once. The circuit then takes two damped steps of a hundredth of a period, unless something else
in it is still on its way: whatever is over sooner is no part of a mean. Where only the shares are new and move the
middle by so little that the coil's current changes by less than 10 mA meanwhile, they are up to a quarter of a period.

A cluster does not begin anew at all, except in `exact`, when a source behind a coil jumps by less than 10 mV, as that
of a motor's model does every 10 us, or a load beside such a motor by so little that the capacitors let its net move by next to nothing.

**pmsm** From each terminal to a star point without a connection:

```
L di/dt = v - v_star - R · i - e        e_n = -(kt / 1.5) · w · sin(poles/2 · angle - n · 120°)
torque  = -(kt / 1.5) · Σ i_n · sin(poles/2 · angle - n · 120°)
```

At angle 0 the magnets lie along phase u. Current across them, of amplitude `I`, gives `kt · I`.

**dcmotor** `L di/dt = v - R · i - kt · w`, `torque = kt · i`.

A shaft stands still at 0 until `nh_circuit_turn` says how it goes on: angle, speed and acceleration, so that
what is induced has no steps. While a motor turns, its cluster never rests, and a step is at most 1/16 of an
electrical turn. `nh_circuit_impulse` is the integral of the torque since the last question, by Simpson's rule over
every step.

## Pins

- Output high: conductance `1/drive_ohms` (default 40 Ω) between the net and the
  net of the pin's supply pin. Low: between the net and the part's ground pin.
  Pulls: the same with `pull_ohms` (default 45 kΩ). A virtual part without a
  supply pin drives from an ideal source of its `volts` parameter (default 3.3 V).
- Every digital pin has a conductance `leakage_amps / Vn` to ground, `Vn` being the
  nominal voltage of its supply net, 3.3 V without one. A constant current would pull
  a floating net to kilovolts.
- `nh_load` is a `load` with `volts_min` 1 V between the supply pin and the
  part's ground pin.
- Protection, of every digital and analog pin of a real part. Pins whose `absolute`
  minimum is below -1 V, such as the gate of a transistor, have none. From below: 2 Ω
  to ground under -0.65 V. From above: 2 Ω to the supply net above `supply + 0.65 V`
  when the definition says `over-supply` up to 1 V, or names a supply and neither
  `over-supply` nor `absolute`; otherwise 2 Ω to ground above `absolute.max + 3 V`;
  nothing when there is no `absolute` either. A pin that may stand more than 1 V above
  its supply, such as that of a bootstrap, has no diode to it. The corner may be rounded
  by at most 10 mV.
- Capacitance of a net: `capacitance` of each pin (default 5 pF for digital and
  analog pins, 0 for others) plus 2 pF per connected pin.
- Input level: rises when `v ≥ vih(vdd)`, falls when `v ≤ vil(vdd)`; defaults
  0.7 and 0.3 of the supply. An input without `supply` states both as fixed
  voltages. While its part is off a cell reads low and nothing counts as a
  transition; when the part comes on each cell takes the level of its net.
- A pin that is wired to nothing has a net of its own.

A net without any path to a source keeps its charge; 1 TΩ to ground makes the
equations solvable. Until its supply reaches `supply_on` a part drives and draws
nothing, but its protection, leakage and capacitance are there. The gate of a transistor leaks
nothing: the 100 nA of its datasheet are the most that the maker lets through, a hundredth is usual,
and what matters is whether a gate that nobody drives any more stays open.

A part whose supply falls below `supply_off` pauses: it starts again 10 µs later at the
earliest, whatever its supply does in between, and only once that is above `supply_on`.
No chip leaves its reset faster, and one whose supply pin is open, so that it lives on
the protection of its other pins, would otherwise go on and off every few nanoseconds.
If it had been on for less than 1 ms the pause is twice as long as the last one, up to
1 ms. A regulator has no pause.

## Injection from outside

`Source`, `Sine`: a voltage behind `ohms` between a net and ground, until replaced. A
net has at most one injection. `Discharge`: a capacitor charged to `volts`, discharged
into the net through `ohms`. It is connected for `20 · ohms · farads` and then gone;
until then steps are at most `ohms · farads / 50`, and the pins and elements of
harness parts on that net are disconnected: a spark meets an open connector.

## Clusters

Ground is fixed. The supply nets, the elements that lie only between supply nets,
ground and inner nodes, and every `ldo` form the **supply clusters**. A signal net
belongs to them too if a transistor, diode, inductor or switch on it conducts
between two different supply nets, or between one and a cable to that of another unit, and a supply
net without a capacitor also if a resistor does.

A device has one supply cluster. A machine has several, each of which takes its steps at its own pace.
Two things keep them apart:

- A wire that carries current to another unit has inductance. It is solved with the unit that holds less charge at its
  supply; one with a source holds most. The other unit is a rail for it, like a supply for a signal cluster, and hears
  what the wire draws. The coil of the wire lies on the side of that rail, so that a jump there is no more than a bend of
  its current. A net with less than 1 µF to ground, as behind the switch of an emergency stop, goes wherever the coil
  pulls it: its wires are solved with it, and those between two such nets keep nothing apart.
- A net with 10 µF or more to ground hardly moves within a step. It is solved with whatever has the most elements on
  it, and is a rail for the others: for the converter behind the bulk capacitor, or the switch in front of it.
  What a regulator holds is solved with it all the same, and so are two such nets with a switch or a shunt between them:
  through milliohms the millivolt that one lost in the last microsecond is hundreds of milliamperes, and a neighbour that
  takes a long step would count them for all of it.
- The coil of a converter ties its output to its input in the same way: 84 mΩ and 44 µF settle within 4 µs, and in steps
  of 6 ms each side would answer to where the other was. Both are solved with one another.

Nobody draws from a cluster that draws from it, be it through others: those are solved together. The clusters are
numbered so that each draws only from those before it, and planned from the last to the first.

The unit at the far end of a wire hears of its current only afterwards. An error in its voltage comes back as
h / (L G) of itself in a step of h seconds, with all cables of the rail side by side as L, and as G what holds the rail
for so long: its sources, its capacitors as C / h, and those behind a resistor or a switch. Where that is more than 0.3
the wire reckons at once with what the rail gives way: by 1 / G for each ampere more than the rail has heard of, times the
number of such wires, as if the others did the same. Then no error grows, however long the step is, and what is assumed
too much of a unit that is alone is put right in the next steps. That takes the longer the more is assumed.
A unit at rest gives way to nothing before its net has moved by half a millivolt: nobody reckons with an answer of it.

Nodes inside of a part that only resistors, coils, switches and sources lead to have no voltage of their own that a
formula could get wrong, so they do not make steps shorter.

What a cluster took from a net and what the net was told of it are compared whenever the two meet again. Where a net of
1 µF or more is off by more than 0.3 V for that, at a current of more than 1 mA, the simulation ends and says so (S020).
What stays below is made up for in the next steps: what is older than the last point of the supplies over as long a time as it took to
gather, where at once would be out of all proportion, and else within the step in which it is found. A signal cluster that slept for 0.15 s behind 62 Ω and a diode was seen
to be off by 1.2 µC when its supply went: the last half millivolt counts for all of its sleep.

What remains falls apart into **signal clusters** that share no free node. They see
the supply nets as fixed voltages.

- One free net with nothing but pins, resistors, capacitors without `esr` and
  `v_half`, and at most a `Source` on it is solved in closed form, piecewise
  between the levels where its protection starts to conduct. Threshold crossings
  are computed, not searched. It has arrived when 10 µV are left.
- An input whose datasheet gives one voltage for both directions goes low again 5 mV below
  it. The solver knows a net that moves to some 0.5 mV, and without that way the input would
  go on and off while the net passes.
- Up to eight voltages between which there are only resistors, switches and capacitors
  without `v_half` are solved in the same way: each is a sum of as many exponentials.
  What is inside a capacitor with `esr` counts as a voltage of its own. A diode from one
  of them to ground is no more than its `cj` while it blocks: when neither `Is` nor one of
  the exponentials in its equation exceeds 0.5 pA, as little as the protection of a pin
  may pass unseen.
- Everything else gets a nodal solver generated for exactly this cluster, and so
  does one of the first two kinds for as long as a `Sine` or `Discharge` acts on it,
  a parameter ramps or a diode conducts.

Supply and signal clusters exchange charge. `band` is 1 mV (`Fast`) or 0.1 mV (`Exact`).
A signal cluster, and every `nh_load`, adds up the charge that it takes from a supply net.
The supply cluster is computed ahead with the currents that it was told last. At an
exchange at time t it is solved again from the last exchange to t with the mean current
that really flowed. An exchange is due

- when the charge taken from a supply net differs from what was assumed by more
  than `band` times the capacitance of that net (at least 10 pF),
- when an element, parameter or injection of the supply cluster changes, and where
  a supply crosses `supply_on` or `supply_off` of a part or the level of an `en`,
- 1 ms after the last one while anything is moving.

How the others learn of a supply net that moves:

- Closed forms and loads see it in stairs. They are told a voltage 0.9 `band` ahead, and
  the next one when the supply is off by `band` from that. So they are at most `band` off,
  as long on one side as on the other, and charges do not add up to an error.
  A net at rest through which no current flows to or from that supply, and whose level all its
  inputs still see in the same way, sleeps on: nothing about it changes (`sleeps_on()`).
- Solvers follow it in every step. When it takes another way than was foreseen, by more
  than `band`, they are solved again.

Supplies rest while everything drawn from them moves them by less than `band`. For each
supply net there is a window of currents, and the supplies are solved for both ends of all
windows: that is the furthest they can move. As long as every current stays in its window
no load that changes disturbs them, and nobody else hears of it. When one leaves its window
the windows are made wider, if the supplies still move by less than `band` then; otherwise
there is an exchange. In a rest

- each supply net is known to `band`,
- charges are exact: what was drawn is made up for at the next exchange. Heat of what lies
  between a source and its loads is that of the mean current of the rest, off by at most
  `band` times the current,
- a current out of the supplies counts for their peaks when it has lasted 3 µs. What a
  shorter pulse adds may be missing, which is less than what moves the supplies by `band`,
- a question for the voltage of a supply is answered with what is drawn at that moment, times
  what each tap pulls the supplies down. That is found again whenever it tells of another swing
  than the ends of the windows: a regulator that blocks, or is at its limit, pulls very
  differently. In no case is the answer further away than the windows allow.

Supplies whose loads come and go so often that they never stand still rest under the same
condition. Those with inductors, or with protection that conducts between them, do not.

What a supply shows for less than 10 ps is neither its lowest nor its highest voltage. A switch that closes takes
the charge of a track, some 10 pF, from the capacitors within a picosecond: tens of amperes through their series
resistance, which no real one would let through so fast. Curves show the point.

A changed mean current is no discontinuity. Charge is conserved exactly, and supply voltages
stay within `2 · band` of those of the circuit solved as one system. For that the supply
clusters use the step tolerances of `Exact` in both cases. Between the units of a machine that is not so while a
cable rings: with 1 µF at both ends of 1 m, a jump of 2 A and a swing of 4 V the units are up to 66 mV (`Fast`) or
16 mV (`Exact`) off ngspice, which is no more than when all are solved as one. A question for a voltage does not
cause an exchange. In the calmer three units of `machine_cable.rs` the worst supply is 7.0 mV (`Exact`) off ngspice, where 10 mV are allowed.
It was 4.5 mV with half as many steps again, most of them of some picoseconds, in which the mean of the cable was reckoned anew each time.

## Integration

Second-order backward differences with variable step (BDF2). The first step after
a discontinuity - an output switched, a parameter changed at once - is 1 ps of
backward Euler and accepted without the error test, the second at most 10 ps. Ramps and sines are evaluated
at the end of each step; only where they start and end are discontinuities.

The step follows the error that the formula makes in it. The formula takes the course for
the parabola through the last two points and the new one; how far the parabola through the
last three points misses the new one tells how wrong that is. The errors may add up to
200 µV + 0.05 % (`Exact`) or 1 mV + 0.2 % (`Fast`) for node voltages and for the drop
`dcr · i` of an inductor, so each step may use a tenth of that (`Exact`), or three tenths
(`Fast`). Supplies count to the finer of the two in both, and with `Exact` each step to three
hundredths of it: they fill for thousands of steps, and the moment in which they are full is a
corner. A node that nothing but the end of a coil holds may be off by 1 V in a step that is shorter
than one swing of the coil with it, except with `Exact`: at such steps the formula takes the energy
out of the swing, which else would be followed for as long as the resistance of the coil lets it go
on. Longer steps have to be as good as everywhere. Within a step the current of a diode or a transistor may differ from a straight
line by 2 % (`Exact`) or 4 % (`Fast`), because it can follow a voltage exponentially that
goes in a straight line itself. Steps are whole picoseconds, and the test never asks for
less than one. Where one is still too long the step is taken with backward Euler: something that
is over within less than a picosecond then arrives and does not swing to the other side.

A step ends early where a voltage crosses an input threshold, so that edges are reported
within 20 ns of the truth or 1 % of the transition time, whichever is larger; and with the
same precision where a supply crosses `supply_on`, `supply_off` or the level of an `en`.
One of more than 10 ns also ends where protection starts or stops to conduct, because
no parabola goes round such a corner. The rule for diodes and transistors, too, is for
steps of more than 10 ns.

A model that would look at a voltage again and again asks `nh_circuit_eye()` to be told when it has moved by so
much, for some 1 ns; no step is made for that, only the moment is looked for on the way that the net goes anyhow. A
signal sees its supplies `band` too high or too low, so nobody is promised less than that, and in `Exact` nobody
is promised anything: there every model looks for itself. Nor is anybody promised anything about a net that is under
way, by so much within 10 ns: its curve may lead a millivolt past where it ends, and a comparator that was called there
turned for nothing.

`nh_circuit_volt_seconds()` is the integral of a voltage since the start, for converters that gather all through a
conversion. What a step ends at is right to its tolerance, and so is this. A net that follows a supply hears of it only
when that has moved by a band, and stands still in between; both ends of a shunt would be apart by that band. So the
copy of a supply counts what it stood at, and what the supply itself had more goes into the integral of the net by as
much as the net follows it: across 5 mohm at 12 V the mean of 1.1 ms is right to 2.5 uV in all three forms
(`tests/gathered.rs`). Before, an INA226 read 7.5 uV too much in full, and up to 24 mV in the small form.

Newton iterates until every node moves by less than 10 µV, and every sixth time goes half the
way, so that no two points can send it to each other for ever. What is inside a capacitor whose
capacitance depends on its voltage stops at 0 before it goes to the other side: from there the
arc tangent leads to the solution from one side, from far away it leads further away. A step that
does not converge in 40 iterations is halved. If it still fails at 1 ps the run stops with
a diagnostic that names the nets and the parts whose currents do not settle.

What is known of a result: a step is as exact as the tolerance of the fidelity, a net at rest to 10 µV,
and one that a pin with `resolution` reads to a tenth of that, or S025 says that it is not. A pin that reads finer than
10 µV and does not say so gets what is known of its net; S039 names it if its part never saw it further than 5 mV
from ground or from what it read elsewhere at that moment. Above that nobody is told: at 5 mV it is one part in 500.

A cluster whose voltages would change by less than 10 µV in the next second is
settled and costs nothing until something disturbs it.

Where a pin tells smaller voltages apart (`resolution` in its package), its cluster stops, rests and
has arrived at a tenth of that instead of 10 µV, but at no less than 1 nV, and its steps may err
less in the same proportion. What it knows of the supplies it draws from is no further off than
`resolution`, or 50 µV if that is more: those copies are told on their own, the others at `band`.
Two kinds of clusters need neither. The supplies stay as they are: what counts between two of them is what flows through the
shunt, and as fine as a pin reads they would never rest. A net alone in closed form is told at `band`, and
whoever reads it gets it with the supplies as they are at that moment (`follow_supplies`): with their shares in it,
and behind them by its time constant.

`rt/` brings its own exp, log, atan, sin and Wright omega in plain C, and everything
is compiled with `-ffp-contract=off` and for the baseline of the architecture, because
the C library picks its implementation by processor. `sqrt` and `fabs` are exact and may
be used.

## Measurements

Closed forms are integrated exactly. In a step charges are those of the formula itself,
and powers and steep currents are integrated along the parabola through its ends and the
point before. Energy delivered by sources equals heat plus the change in stored energy
within 1 %; a test checks that.

**Nets.** Extremes, time integral, last value. Transitions as the first input on the net
sees them, i.e. the first pin for which `PinKind::has_input()` holds. `rise` and `fall`:
the slowest complete transition between 30 and 70 % of `Vn` of that pin. `lowest_high`
and `highest_low`: extremes of the voltage at the moment a level ends, i.e. just before
the net starts to leave it. A net that turns back before it has gone a quarter of the way
between `vil` and `vih` has not come to another level. These four count only while the supply of that pin has at
least 90 % of its nominal voltage: on its way up or down a supply takes its signals along.
For supply nets `settled_*`: extremes since the net first stayed within 5 % of its nominal
voltage for 1 ms.

**Pins** with an input cell, an output stage or protection. Extremes of voltage and
of voltage above supply. `drive_amps`: largest current through the output stage.
`clamp_amps`, `clamp_coulombs`: peak and total through the protection,
`clamp_sustained_amps`: peak after a first-order low-pass of 1 ms. `doubtful`: how
often the voltage left the guaranteed level (below `vih` while reading high, above
`vil` while reading low) and came back without the input switching. It is not counted
while the supply of the pin is below 90 % of its nominal voltage, nor for the pins of an
I2C port, whose acknowledge causes such bumps, nor for those of an analog converter.

**Parts.** The current of a part with a behavioural supply is everything that enters
its supply pin: `nh_load`, output stages, pull-ups. Any other part is measured at its
first element; a part without elements reports zeros. Averages are of the
magnitude, also those that `expect current` compares: what flows into a capacitor and out
again counts twice and does not cancel. That is seen as far as the voltage of its net is
known: for every change of a load up to `band` + 0.3 mV times the capacitance, and 0.2 % of
what flows, may be missing or be too much. Power is heat: what elements, output stages,
pulls, protection and loads of the part dissipate, not what they store or pass on.

**Supply.** Sum over all `supply` elements of harness parts and every injected `Source`,
counted positive when they deliver. `peak_at` is the end of the step in which the last peak
showed that was more than 0.1 % higher than the one before.

Peak currents and powers, `clamp_amps` excepted, are taken after a first-order
low-pass of 1 µs: no rating is about the picosecond in which a contact discharges a
few picofarads. A peak may be told up to 0.2 % too low: what cannot exceed the last one by
more than that is not looked at.

**Volts and amperes at once.** Of each field-effect transistor that is a part of its own the joules are summed that its channel turns into heat, and those
joules times the volts from drain to source: over a step both go by the trapezium. For windows of 0.1, 0.2, 0.4 .. 102.4 ms both sums are kept at the edges of the last 64
slices of a window, and of each width the window with most joules counts, with its volts averaged by the joules. A window begins at an edge, so it may miss
up to 1/128 of its width at either end of a pulse. While a bridge stands for its mean (above) nothing is summed.

## The small form

`small.c` stands in the place of `circuit.c` when many finished boards are played together. It has the same tables, the same solvers and the
same constants of every element (`nh_cards.h`), so nobody has to describe a board a second time. It differs in what it takes the time for, and
each of these has a reason why nobody at a plug, no input of the firmware, no eye and no ear notices:

| what | why it may |
|---|---|
| A cluster without coil, battery, amplifier and contact that may draw an arc and with less than 1 nF, no capacitor of which takes more than 2 us through the resistors beside it, is where it comes to rest, 1 ns after a change | With a pull-up of 10 kohm that is 10 us of a rise that ends at the same voltage. Its inputs still hear of the edge when the rise gets to their level, for a controller of a bus waits for that: one step of 100 ns tells the time constant of each node, once for each solution that is kept. Below 10 ns they hear at once. What its capacitances take is not counted. A line that has been let go comes to its rest in a millisecond; who pulls it before is heard by the time constant of that pull, counted from where the line was let go |
| A bus on which many boards hang may have 1 nF for every eight supplies that it touches | 60 m with 61 transceivers have 7.6 nF, and between two resistors of 120 ohm they are over in half a microsecond. Of a node that seems to take more than 20 us a second step of 20 us says whether it does: on such a line some stand still at first while the others go up and down |
| What a board has behind capacitors of 10 uF is solved apart from the line that more than three boards hang on (`is_long_line` in `src/circuit/plan.rs`) | Whenever one of 60 controllers woke at a byte, the volts of all boards were solved anew |
| It keeps its last four solutions by the state of its pins | Nothing else in it has changed, or they are forgotten |
| Whoever reads the volts of such a cluster gets where they are on their way there. One of whose nodes takes more than 20 us goes in steps from then on | The first number of a converter behind a foil or a pull-up is another one than the next |
| While a source is on a ramp such a cluster is solved 64 times | Its currents bend where a diode begins to conduct, and the two ends of a surge say nothing of that |
| A cluster that drags behind a supply which drifts has drifted with it since its last word, and not jumped at its end; a supply that jumped lies at the end where its mean says | The divider at FB of a converter was behind by all of the way of each word, and its output 30 mV too high |
| A supply tells its word when an input behind a divider of it turns, and not first when it has gone its band | At 5 V that a broken charger raises by 50 mV in each microsecond a protection switched off a microsecond late |
| Where a pin tells less than 0.8 of the usual step apart, its cluster is held closer by as much and by 0.3 more, and rests as much later | What a load of a scale leaves behind in the filter was 64 steps of a converter with 24 bits |
| All others go on in steps whose first after a jump is 1 us, and in finer ones where an input listens | What is over by then no sampled input sees. The charge that flows meanwhile is counted. The time of an edge is that of the parabola through three points, for a slow enable pin says when a whole module starts |
| Where an input turns, that first step is 3 ns | On a straight line over 1 us each beat of a bus came half a microsecond late, and the gate of a transistor has its delay in nanoseconds |
| What the supplies of a cluster give in a step may be off by 5 % between the formula of the step and its two ends | A source that comes down in a millisecond moves no voltage behind a clamp, but its current goes from all to nothing |
| The current of a coil that a model asks for is solved to 0.05 %, and both ends of a resistor that one asks for to 1 mV and 1 ‰ | An ear at a loudspeaker hears the square of it |
| Where a model asks for the current of a resistor beside a coil, that coil is solved to 0.1 % after its switch has turned, and so is what flows into a capacitor with a resistance | From two looks 40 ns apart a step-up converter knows when its pulse has to end. 2 mA that 30 pF at the switch still gave made the pulse end 200 ns early, and the output 1.5 V too low |
| A supply hears from its loads when they have taken what moves it by 2 mV or 0.1 %, not more often than every 10 us, and gets their mean until then | The charge is the same. What a load does within 10 us stays in the capacitors of the supply |
| But at once when they have taken what its capacitors alone have in 0.3 V | How little a supply gives way is known from the times before. A bridge that took 1 A behind a switch that had just opened was 0.8 V below where it switches off before anybody looked |
| They hear from it when it has moved by as much, not more often than every 1 us | It is less than any threshold of an input is known to |
| Unless it leaps by more than 0.3 V: then its first word is 1 ns after, and each further one waits half as long as it has been on its way | The inputs of a chip are above its supply until that is there, and a tenth of an ampere goes into each of them meanwhile |
| Where current flows from one supply to another through the same part, each tells as soon as that current is off by 2 %, at 1 mV at the least | Over 10 ohm and a diode the 50 mV that a load at 24 V does not hear of are 4 mA |
| A filter hears of a supply as the mean of the time that has passed, what hangs on the supply by resistors alone follows it at once | A comparator that saw one of its dividers before a dip of the supply and the other after it would switch |
| A cluster with a filter gets the mean of a supply since the last time, and after 1 ms also what is less | A filter before a converter adds up small errors for as long as its time constant |
| Whoever reads a voltage gets it solved for this moment, with the supplies behind it, where the line through a step may be 0.1 mV off | A converter tells 1 mV apart, and a step that is good for a level is not good for it |
| A comparator or a protection whose inputs are far from turning does not look at them, but is told when one has moved half the way (`nh_call_when`) | It would see nothing new. The way is at least twice what the voltages may be off, or it looks as before |
| What a converter looks at, the supplies of that, and what else hangs on these with capacitors of 1 % of theirs and more, and what an input hears is solved to 1 mV and 1 ‰, everything else to 25 mV and 5 % | One of 10 bits has steps of 3 mV. A filter beside it that nobody reads gives back a charge, and the supply misses it if the filter is wrong |
| An input hears nothing while its chip has no supply | In full it does neither, and what a line does then says nothing of anybody |
| A chip that asks for its own supply gets the line through the step, but not one that has just read an input | It wants to know what it takes. A converter compares both, and gets both solved |
| Behind a pin with a slow capacitor, such as the enable pin of a module, a node is solved to 0.2 mV and 0.2 ‰, and to 60 uV and 0.06 ‰ if nothing but that is in its cluster, or if it is an input for high and low that lies beside supplies | When it turns decides when all begins that the module does. The reset of a controller behind 100 nF comes 4 us for each millivolt, and a turn of its firmware begins with that; a button that turns 10 us early may be seen a whole turn early |
| Who asks to hear when a pin has moved gets a new step from that moment on, and is refused while the pin is still on its way to where the circuit has it already | The step ahead was made for nobody: a comparator behind 10 kohm and 10 nF was 50 us late. And one whose supply fell from 12 V to 6 V at once was never called |
| A bridge that goes by the means of its pulses, and a motor, go on in steps of up to 1/32 of an electrical turn | The equations are those of `circuit.c` (`nh_bridges.h`), and between two changes of the pulses nothing jumps |
| The coil of a converter is solved with its output and its input, and so is a node that a capacitor and a resistor lead to a supply | Over 40 mohm a millivolt by which the coil has not yet heard of its output is 25 mA, all the time to one side, and a capacitor would hand on each jump by which a load hears of its supply |
| So are a capacitor that less than 10 ohm and 10 us tie to a supply, a net between nothing but diodes, and a capacitor that switches or diodes hang now on one supply and now on another, if it has more than a tenth of what one of these has | It takes the ringing out of a plug, clamps it or carries a charge within a microsecond. Told of each other afterwards, a plug with 28 V rang up to 50 V instead of 32 V, and an inverter with 60 mA was 0.14 V short |
| What a supply still owes its loads it gives within 20 us | Their charge is right. Over as long as it has come together, a chip that has gone to sleep would seem to take microamperes for a millisecond |
| Beside a coil the steps after a contact or the gate of a transistor has moved begin at 5 ns in place of 1 us | A coil counts how long each switch was on: 1 us at the start of a bridge was a tenth of its current. A contact that closes leaves behind diodes what the ringing of the wires has pushed there |
| Whoever interrupts a long step again and again makes the next ones shorter, but not shorter than four times what was left | Between the ends of a long step lies no straight line, and it would be solved again for each look |
| A pin that changes several times at one moment, and several pins at one moment, are solved once | Between them no time has passed |
| Nets that nobody hears are solved to 25 mV and 5 %, but not those that a scenario, a promise or a curve names (`nh_circuit_look_at`): these to 1 mV and 1 ‰ | What nobody hears only feeds what is held closer. A supply without a load stays where an error has left it |
| When a regulator that has given all it can reaches its voltage, the curve before that is forgotten; a load that jumps on the way is taken from the capacitors, and the curve goes on | Over the second order a third of the slope from before would go on behind the edge. The first order over the whole step would bend what was bent by itself: an output that rises by its own current came 0.8 us early |
| Where a step ends is where it comes to rest only for steps of up to 10 us | Whoever looks sees the line to its end: a load that came after a rest lowered its supply over 5 ms |
| No crests, no heat of a moment, no doubts about levels, no slopes | Only the judge of single parts asks for them, and the board has been judged. They are 0 in the report of a small run |

None of that is believed: `small::apart` compares each scenario with the full run. A bridge without a coil has no mean, and there are no injections; `S042`
names the part, and an injection ends the run.

## Known limits

All of these were seen in circuits put together at random, whose values no device has.
`NIHILO_SEEDS=a..b` runs them in `tests/circuit_rules.rs` and `tests/circuit_referee.rs`.

- After a jump a voltage whose time constant is 1 ps or less may go about 2 % too far: 5 V
  through 1 mΩ into 200 pF shows 5.13 V. Nothing in the circuit is that fast, only its first
  step (seed 3066).
- When a supply net falls by volts within 1 ps, a signal is compared with a supply that has
  already gone. The voltage above the supply and the current through the protection come out
  too high (seeds 5306 and 5309).
- `Fast` may be off by a tenth and more in the charge through an inductor where that is only
  nanocoulombs (seeds 77, 1032 and 5695).
- A load of 95 A on a supply that cannot deliver it may end the run with the diagnostic that
  there is no solution (seed 8268).
- What may be missing from a supply net is reckoned by all its capacitance, also by that
  behind a series resistance. A net with nothing but such a capacitor, tied by nanofarads to a
  signal that is pulled hard, stays where it was for a nanosecond and then falls by volts at
  once (seed 5823, `Exact`). With a ceramic capacitor at the net this does not happen.
- Seed 5627 takes minutes in `Exact`, and in `Fast` its supply settles elsewhere than that of
  the referee.
