# Architecture

Nihilo compiles one hardware source to two targets: a native executable that
behaves like the finished device, and the files a factory needs to build it.

```
 hw/main.nhl ─┐                          ┌─ nihilo-native ──► ./sentinel      (sim, evolve, redteam)
 fw/*.c       ├─► nihilo-lang ─► Design ─┤
 registry/    ┘        │                 ├─ nihilo-check  ──► diagnostics
                       │                 ├─ nihilo-fab    ──► Layout, Gerber, drill, BOM, CPL
                   nihilo.lock           ├─ nihilo-mech   ──► STEP, STL, jig
                                         └─ nihilo-physics ─► heat, rail drop, edges, emissions
 Gerber, drill, scans, firmware.bin ──► nihilo-decompile ──► hw/main.nhl
```

| crate | job | may depend on |
|---|---|---|
| `nihilo-ir` | types every stage shares: `Design`, `Layout`, `Diag`, reports | nothing |
| `nihilo-geom` | plane geometry: exact gaps, areas of polygons, areas with arcs | ir |
| `nihilo-lang` | project directory → `Design`: parser, packages, inference, pin assignment | ir |
| `nihilo-native` | `Design` + firmware → executable → `Session`; the C runtime is in `rt/`, the firmware interface in `fw/` | ir, lang |
| `nihilo-check` | static laws, milliseconds | ir |
| `nihilo-fab` | placement, routing, design rules, factory files | ir, geom |
| `nihilo-mech` | enclosure and jig solids, STEP and STL | ir, geom |
| `nihilo-physics` | steady heat, copper drop, edge quality, emission estimate | ir, geom |
| `nihilo-lab` | whatever needs many simulations: evolve, redteam, test plan and its coverage | ir, lang, native, check |
| `nihilo-decompile` | factory data or scans → source | ir, geom, lang |
| `nihilo` | the CLI, the MCP server, the viewer, order packages, `init` | all |

`registry/` holds the standard packages. It is compiled into the binary.
[LANGUAGE.md](LANGUAGE.md) describes the source language.

## Rules for the whole code base

- **One source of truth.** A fact about a part lives in its package and nowhere
  else. Firmware learns pins, peripherals and part values from the generated
  `board.h`; the simulator, the layout and the test plan read the same `Design`.
- **Same input, same output.** Every stage is deterministic, whatever the number
  of threads: seeds are explicit, no result depends on hash-map order, on the
  clock or on which thread finished first. Only `host_seconds` may differ.
- **Units.** `f64` in SI base units. Geometry is in millimetres and says so in
  the name (`_mm`). Temperatures are °C.
- **Every complaint is a `Diag`** with a stable code that `nihilo explain`
  documents (`docs/DIAGNOSTICS.md`). Stages collect as many as they can instead
  of stopping at the first. Bad user input never panics.
- **Nothing is claimed that was not computed.** Estimates carry their basis.
  What a stage does not model is listed in [STATUS.md](STATUS.md).
- **Third-party EDA tools are referees, not parts.** ngspice, QEMU, KiCad, gerbv
  and OpenCASCADE appear only in tests. A test whose referee is not installed
  says so and passes; CI installs all of them. At run time Nihilo needs one
  thing: clang with lld (`NIHILO_CLANG` overrides the name).

## The native back end

`nihilo_native::build(&Project, &Design, Fidelity)` produces one executable. It
is linked from objects that are compiled separately and cached under the hash of
everything that went into them, so an edit recompiles only what it touches:

| object | content | changes when |
|---|---|---|
| runtime | `rt/*.c`: scheduler, analog kernel, I2C decoding, protocol | Nihilo changes |
| models | one per behavioural model used | its package changes |
| firmware | the firmware image translated to C | firmware or `board.h` changes |
| board | netlist tables and the solver generated for this circuit | the netlist changes |

Part *values* are data, not code: changing a resistor recompiles nothing.

### Device state

Everything that changes during a run lives in one block of bytes per simulated
device, without pointers in it. A snapshot is a `memcpy`; several devices are
several blocks; a snapshot saved by one process continues in another process of
the same image. Models are written against `rt/nh_model.h`, processor models
also against `rt/nh_cpu.h`. These two headers are the contract; read them first.

### Time

Time is an unsigned 64-bit count of picoseconds and never goes backwards. The
scheduler alternates between the core and everything else:

```
loop
    t = earliest of: model wake-ups, analog steps, scenario steps, end of run
    if the core is awake
        run translated code from now until t, or until it falls asleep,
        or until something it did created an earlier t
        now = where the core stopped
        if now < t: continue
    else
        now = t
    deliver everything due, in part order
```

The core stops at the first basic block boundary at or after `t`, so an event can
be delivered late by one block (at most 64 cycles). An event is delivered at
`now`, never at a past time. Hence the rule for models: compute periodic times
from the time you asked for, not from `nh_now()`.

Interrupts are taken between blocks only. A SoC model that finds one pending
while it handles a register access asks for `nh_wake_at(p, nh_now(p))` and
changes `pc` when that wake arrives.

### Circuit

The electrical truth is the net voltage. Pins are never copied to each other;
they are conductances into the same node.

- A digital output is a conductance (`1/drive`) to the net of its supply pin when
  high and to the part's ground when low. Pulls work the same way. A virtual part
  whose output names no supply drives from an ideal source of its `volts`
  parameter.
- A digital input switches to high above its `vih` and back to low below its
  `vil`, both evaluated at the present supply voltage. The levels a datasheet
  guarantees are thus the levels that count.
- Every net carries the capacitance of its pins (5 pF where the datasheet is
  silent, nothing for passives) plus 2 pF for each pin's share of the trace.
- An input or output with `over-supply` in its definition has clamp diodes to its
  supply and from ground (`Exact` only). Their peak current and charge are
  recorded per pin.
- A behavioural model is off, high-impedance and draws nothing until its supply
  exceeds `supply_on`; it stops below `supply_off` and starts from zeroed state.
- At time 0 everything is discharged.

Elements are those of `ElementKind`; the equations, defaults and tolerances are in
[`rt/analog.md`](../crates/nihilo-native/rt/analog.md).
The generator cuts the circuit into clusters that share no free node:

- **One free net, linear elements, fixed neighbours** (most signals): solved in
  closed form; threshold crossings are computed, not searched.
- **Anything else**: a nodal solver generated for exactly this cluster, with
  variable-step second-order integration. A cluster that has settled costs
  nothing until something disturbs it.

In `Fidelity::Fast`, supply nets (`net NAME 3.3V`) are fixed neighbours for signal
clusters and in turn see the averaged current of everything attached. In
`Fidelity::Exact` the whole circuit is one cluster. Both are checked against
ngspice.

### Firmware

`fw/hal.h` is what portable firmware sees; every microcontroller package
implements it. `board.h` is generated from the `Design`:

```c
#define BOARD_NAME "sentinel"
#define BOARD_LED     HAL_PIN(PD4)                       /* mcu.out(led)    */
#define BOARD_BUZZ    HAL_PWM(PD2, TIM1, 1, 0)           /* mcu.pwm(buzz)   */
#define BOARD_BUS     HAL_I2C(PC1, PC2, I2C1)            /* mcu.i2c(bus)    */
#define BOARD_LINK    HAL_UART(PD5, PD6, USART1)         /* mcu.uart(link)  */
#define BOARD_VSENSE  HAL_ADC(PA2, 0)                    /* mcu.adc(vsense) */
#define BOARD_REMAP_TIM1 0                               /* pin-mux fields  */
#define BOARD_ENV_ADDRESS 0x44                           /* I2C targets     */
#define BOARD_USB_RCC1_OHMS 5100                         /* part values     */
#define BOARD_V3V3_MILLIVOLTS 3300                       /* supplies        */
```

Rules: names are upper case with everything that is not a letter or digit turned
into `_`. `HAL_PIN` serves both `in` and `out`. The last argument of `HAL_PWM` is
the `complementary` attribute of the pin map, that of `HAL_ADC` its `channel`.
Resistances are in ohms, capacitances in picofarads (`_PICOFARADS`), rounded.

The image is linked by clang for the real chip. The same bytes are flashed in the
factory and translated for the simulator: `aot.rs` decodes RV32 (E or I, C, M,
Zicsr) and emits C, counting the cycles each block takes. Code it did not find
ahead of time, or that runs from RAM, is interpreted.

### Rust interface

```rust
pub fn build_firmware(p: &Project, d: &Design) -> Result<Option<Firmware>, Diags>;
pub fn build(p: &Project, d: &Design, f: Fidelity) -> Result<Image, Diags>;

impl Session {                                    // one process running an Image
    pub fn start(image: &Image, d: &Design, nodes: usize) -> Result<Session, Diag>;
    pub fn now(&self) -> f64;
    pub fn run_until(&mut self, seconds: f64) -> Result<(), Diag>;
    // `node: None` addresses all devices. `over` ramps linearly.
    pub fn stimulus(&mut self, node: Option<usize>, part: PartId, name: &str, value: f64, over: f64) -> Result<(), Diag>;
    pub fn ambient(&mut self, node: Option<usize>, celsius: f64, over: f64) -> Result<(), Diag>;
    pub fn param(&mut self, node: Option<usize>, part: PartId, element: &str, param: &str, value: f64) -> Result<(), Diag>;
    pub fn send(&mut self, node: Option<usize>, part: PartId, bytes: &[u8]) -> Result<(), Diag>;
    /// Touches a net with something from outside: a probe, a short, a spark.
    pub fn inject(&mut self, node: Option<usize>, net: NetId, what: Injection) -> Result<(), Diag>;
    pub fn volts(&mut self, node: usize, net: NetId) -> Result<f64, Diag>;
    pub fn snapshot(&mut self) -> Result<Snapshot, Diag>;
    pub fn restore(&mut self, s: &Snapshot) -> Result<(), Diag>;
    /// Statistics since the start or the last `reset_stats`.
    pub fn report(&mut self) -> Result<Vec<NodeReport>, Diag>;
    pub fn reset_stats(&mut self) -> Result<(), Diag>;
}

pub enum Injection {
    None,
    Source { volts: f64, ohms: f64 },
    Sine { offset: f64, amplitude: f64, hertz: f64, ohms: f64 },
    /// A charged capacitor behind a resistor: the usual ESD models.
    Discharge { volts: f64, farads: f64, ohms: f64 },
}

pub fn run_scenario(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<SimReport, Diag>;
```

Windows of expectations are evaluated inside the runtime, on every solver step,
not by sampling from Rust. A scenario of several nodes advances them in turns no
longer than the shortest delay of the link between them.

## The physical back end

```rust
// nihilo-fab
pub fn layout(d: &Design, o: &LayoutOptions) -> Result<Layout, Diags>;   // place, route, pour
pub fn drc(d: &Design, l: &Layout) -> Diags;                             // independent of how `l` was made
pub fn factory_files(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)>;  // Gerber, drill, BOM, CPL
pub fn kicad_pcb(d: &Design, l: &Layout) -> String;
pub fn cost(d: &Design, quantity: u32) -> CostReport;

// nihilo-mech
pub fn enclosure(d: &Design, l: &Layout) -> Result<Vec<Solid>, Diags>;   // base, lid; empty without `enclosure`
pub fn jig(d: &Design, l: &Layout, plan: &TestPlan) -> Vec<Solid>;
impl Solid { pub fn step(&self) -> String; pub fn stl(&self) -> Vec<u8>; pub fn mesh(&self) -> Mesh; }

// nihilo-physics
pub fn heat(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64) -> ThermalReport;
pub fn rail_drop(d: &Design, l: &Layout, amps: &[(PinRef, f64)]) -> Vec<RailDrop>;
```

Board coordinates: millimetres, lower-left corner of the outline at (0, 0), y up,
seen from the component side. Footprints: origin at the pick-and-place centre.
`Placement::apply` is the only place that maps one to the other.

`drc` measures the finished geometry exactly and shares no code with the router
beyond the geometry primitives; KiCad's checker confirms it in tests. Nets are
extracted again from the copper, so a layout that connects the wrong things
cannot pass.

`fab` refuses to write a package while any stage reports an error.

## Numbers to beat

Measured on the example device, one core, release build.

| | target |
|---|---|
| `check`, source to diagnostics | < 50 ms |
| rebuild after changing a part value | 0 |
| rebuild after changing one net | < 1 s |
| `sim`, fast | ≥ 100 × real time |
| `sim`, exact | ≥ 1 × real time |
| layout | < 30 s |
