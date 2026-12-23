# Circuit equations

What the generated solvers compute, and what the ngspice netlists used as referee
in the tests contain. Voltages are against ground; `T` is the ambient of the
device in °C; `Vt = 25.69 mV` (25 °C) everywhere, because the temperature
coefficients below already carry the temperature dependence.

## Elements

**resistor** `i = (va - vb) / R`, `R = ohms (1 + tc (T - 25))`, never below 1 mΩ.

**capacitor** `dq/dt = i`, `va - vb = vc + esr · i`, with

```
q = farads · vc                             v_half = 0
  = farads · v_half · atan(vc / v_half)     otherwise
```

Ceramic capacitors lose capacitance under bias, `C = farads / (1 + (vc/v_half)²)`:
`v_half` is the voltage at which half is left.

**inductor** `henries · di/dt = va - vb - dcr · i`.

**diode** (anode a, cathode k, `v = va - vk`)

```
i  = Is (exp((v - rs i) / (n Vt)) - 1) - Ibr + cj dv/dt
Is = is · exp(-tc_v (T - 25) / (n Vt))
Ibr = 0                                  if bv = 0
    = s/rbv · ln(1 + exp((-v - bv)/s))   otherwise, s = 50 mV
```

The equation with `rs` has the closed solution
`i = n Vt/rs · ω(ln(Is rs/(n Vt)) + (v + Is rs)/(n Vt)) - Is` with the Wright omega
function, so a diode costs no extra node and never overflows.

**nmos** (d, g, s). With `vds < 0` drain and source trade places.

```
vov = 2ν ln(1 + exp((vgs - vto) / 2ν)),  ν = 39 mV       smooth turn-on
i0  = kp (vov vds - vds²/2)(1 + lambda vds)              vds < vov
    = kp/2 · vov² (1 + lambda vds)                       vds ≥ vov
id  = i0 / (1 + rds · i0/vds)
```

plus `cgs`, `cgd`, `cds` and a body diode from source to drain (`body_is`,
`body_n`, `body_rs`). **pmos** is the mirror image: all voltages and currents
change sign, `vto` is given as a positive number for a normally-off part, and the
body diode runs from drain to source.

**ldo** (in, out, gnd, en)

```
target = ramp · (volts + line (vin - volts))
io     = max(0, min((target - vout)/out_ohms, (vin - dropout_volts - vout)/dropout_ohms, most))
iin    = io + iq
most   = limit                                                  short = 0
       = short + (limit - short) · clamp(vout / volts, 0, 1)    otherwise
```

`short` is the current into a shorted output of a regulator that folds back.

`ramp` rises linearly from 0 to 1 in `soft_start` seconds while enabled and is 0
otherwise. Enabled means `en_volts = 0` or `ven > en_volts`, with 10 % hysteresis.
Corners are rounded by at most 1 mA; `io` is below 1 µA at `vout ≥ target`. The
loop itself is ideal: no load-step undershoot beyond `out_ohms`, no thermal
shutdown.

**switch** a resistor of `ron` when `closed ≥ 0.5`, else `roff`.

**supply** `i = (volts - (vp - vm)) / ohms`, sourcing or sinking.

**load** `i = amps · clamp((vp - vm) / volts_min, 0, 1)`.

## Pins

- Output high: conductance `1/drive_ohms` (default 40 Ω) between the net and the
  net of the pin's supply pin. Low: between the net and the part's ground pin.
  Pulls: the same with `pull_ohms` (default 45 kΩ). A virtual part without a
  supply pin drives from an ideal source of its `volts` parameter (default 3.3 V).
- Every digital pin leaks `leakage_amps` (default 0) to ground.
- `nh_load` is a `load` with `volts_min` 0.5 V between the supply pin and the
  part's ground pin.
- Clamps (`Exact`): diodes `is = 1e-14`, `n = 1`, `rs = 2 Ω` from the net to the
  supply and from ground to the net.
- Capacitance of a net: `capacitance` of each pin (default 5 pF for digital and
  analog pins, 0 for others) plus 2 pF per connected pin.
- Input level: rises when `v ≥ vih(vdd)`, falls when `v ≤ vil(vdd)`; defaults
  0.7 and 0.3 of the supply.

A net without any path to a source keeps its charge; 1 TΩ to ground makes the
equations solvable.

## Injection from outside

`Source`, `Sine`: a voltage behind `ohms` between a net and ground. `Discharge`: a
capacitor charged to `volts`, discharged into the net through `ohms`; while it is
active steps are at most `ohms · farads / 50`.

## Integration

Second-order backward differences with variable step (BDF2); a backward Euler step
after every discontinuity: an input switched, a parameter changed, a source moved.
The step follows the difference between predicted and solved voltage: at most
200 µV + 0.05 % (`Exact`) or 1 mV + 0.2 % (`Fast`). A step ends early when a
voltage is about to cross an input threshold, so that edges are reported within
20 ns of the truth or 1 % of the transition time, whichever is larger.

Newton iterates until every node moves by less than 10 µV; a step that does not
converge in 20 iterations is halved. If the step falls below 1 fs the run stops
with a diagnostic that names the net. Results are never silently wrong.

A cluster whose voltages would change by less than 10 µV in the next second is
settled and sleeps.

## Bookkeeping

For every element: average and peak current, peak voltage, energy. For every pin:
extremes of voltage, of voltage above supply, clamp current and charge. For every
net: extremes, average, last value, logic transitions. Closed-form clusters
integrate exactly; solved clusters use the trapezoid rule per step. Energy
delivered by sources equals energy dissipated plus the change in stored energy
within 1 %; a test checks that.
