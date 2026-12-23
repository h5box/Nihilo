//! What the stages report. Plain data: the CLI prints it, the viewer draws it,
//! agents read it as JSON. Part, pin and net references are indices into the
//! [`Design`](crate::Design) the report was made from.

use crate::{Diag, NetId, PartId, PinRef, Quantity, Severity, Span};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    /// Everyday tier: supply rails couple to signals only through averaged
    /// currents, input clamps are left out.
    Fast,
    /// The whole circuit is one system of equations, clamps included. What
    /// attacks and final sign-off run on.
    Exact,
}

// ---------------------------------------------------------------------------
// sim

/// One run of one scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimReport {
    pub scenario: String,
    pub fidelity: Fidelity,
    /// Every check held and no model reported a fault.
    pub passed: bool,
    /// Simulated seconds.
    pub seconds: f64,
    /// Host seconds. The only field that differs between identical runs.
    pub host_seconds: f64,
    pub checks: Vec<CheckResult>,
    pub nodes: Vec<NodeReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    /// The expectation as written in the scenario.
    pub text: String,
    pub node: usize,
    pub passed: bool,
    /// What was seen instead or as well: `3.29V..3.31V`, `at 1.02s`.
    pub measured: String,
    /// When the outcome was decided, simulated seconds.
    pub at: Option<f64>,
    pub span: Option<Span>,
}

/// What happened inside one of the simulated devices.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeReport {
    /// Text each terminal received, by part path.
    pub consoles: BTreeMap<String, String>,
    pub log: Vec<LogLine>,
    pub supply: SupplyUse,
    /// Per part, parallel to `Design::parts`.
    pub parts: Vec<PartStress>,
    /// Pins with an input cell or a clamp.
    pub pins: Vec<PinStress>,
    /// Per net, parallel to `Design::nets`.
    pub nets: Vec<NetStress>,
    pub frames: Vec<Frame>,
    pub firmware: Option<FirmwareUse>,
    pub waves: Vec<Wave>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub at: f64,
    /// Path of the part that said it.
    pub part: String,
    pub text: String,
    /// Something the real part would not forgive.
    pub fault: bool,
}

/// Sum over every simulated power source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SupplyUse {
    pub avg_amps: f64,
    pub peak_amps: f64,
    pub joules: f64,
}

/// Electrical load on a part. For a part with a behavioural model, current is
/// what it draws from its supply; otherwise it is the current through its
/// principal element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartStress {
    pub avg_amps: f64,
    pub peak_amps: f64,
    pub peak_volts: f64,
    pub avg_watts: f64,
    pub peak_watts: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinStress {
    pub pin: PinRef,
    pub min_volts: f64,
    pub max_volts: f64,
    /// Largest excursion above the pin's own supply (negative: stayed below).
    pub over_supply_volts: f64,
    /// Peak current and total charge forced through the input clamps.
    pub clamp_amps: f64,
    pub clamp_coulombs: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetStress {
    pub min_volts: f64,
    pub max_volts: f64,
    pub avg_volts: f64,
    pub final_volts: f64,
    /// Logic transitions seen by the first input on the net.
    pub edges: u64,
}

/// Picture on a display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub part: PartId,
    pub at: f64,
    pub width: u32,
    pub height: u32,
    /// 1 (grey) or 3 (RGB) bytes per pixel, rows top to bottom, base64.
    pub channels: u8,
    pub pixels: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FirmwareUse {
    /// Share of time the core was executing, 0..1.
    pub busy: f64,
    pub instructions: u64,
    pub flash_bytes: u32,
    pub flash_total: u32,
    /// Static data plus deepest stack seen.
    pub ram_bytes: u32,
    pub ram_total: u32,
    pub stack_bytes: u32,
}

/// Voltage over time, thinned out so that connecting the points stays within a
/// pixel of the truth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wave {
    pub net: NetId,
    /// `(seconds, volts)`
    pub points: Vec<(f64, f64)>,
}

// ---------------------------------------------------------------------------
// physics

/// Steady-state temperature of the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThermalReport {
    /// Air around the enclosure, or around the board without one.
    pub ambient_c: f64,
    /// Air inside the enclosure.
    pub inside_c: f64,
    pub cell_mm: f64,
    pub columns: usize,
    pub rows: usize,
    /// Board temperature per cell, row 0 at the bottom edge.
    pub board_c: Vec<f32>,
    pub parts: Vec<PartHeat>,
    /// Relative mismatch between heat produced and heat given off; tells how
    /// far the solver converged.
    pub imbalance: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartHeat {
    pub part: PartId,
    pub watts: f64,
    /// Board under the part.
    pub board_c: f64,
    pub junction_c: f64,
    pub limit_c: Option<f64>,
}

/// Voltage lost in the copper of a supply net.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RailDrop {
    pub net: NetId,
    pub amps: f64,
    pub worst_volts: f64,
    /// The pin that sees it.
    pub at: PinRef,
    /// Highest current per track width, A/mm.
    pub amps_per_mm: f64,
}

/// Edge quality of a digital net, measured in simulation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeReport {
    pub net: NetId,
    pub rise_seconds: f64,
    pub fall_seconds: f64,
    /// What the interface standard allows, when there is one.
    pub limit_seconds: Option<f64>,
    /// Lowest high level and highest low level, against the receiver's
    /// thresholds.
    pub high_margin_volts: f64,
    pub low_margin_volts: f64,
}

/// Rough far-field estimate from loop area and edge rate. An early warning, not
/// a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmissionReport {
    pub net: NetId,
    pub hertz: f64,
    pub dbuv_per_m: f64,
    pub limit_dbuv_per_m: f64,
}

// ---------------------------------------------------------------------------
// fab

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CostReport {
    pub quantity: u32,
    pub lines: Vec<BomLine>,
    /// Material per device.
    pub parts_usd: f64,
    /// Everything that is not a part, per device: board, assembly, enclosure.
    /// Estimates carry their basis in `basis`.
    pub extras: Vec<CostItem>,
    pub total_usd: f64,
    /// Oldest date among the prices used.
    pub as_of: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BomLine {
    /// Reference designators, natural order.
    pub refdes: Vec<String>,
    pub value: Option<Quantity>,
    pub description: String,
    pub footprint: String,
    pub maker: String,
    pub mpn: String,
    pub lcsc: Option<String>,
    /// Pieces per device.
    pub count: u32,
    pub unit_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CostItem {
    pub what: String,
    pub usd: f64,
    pub basis: String,
}

/// A file of the production package.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    /// Path inside the package, `/`-separated.
    pub path: String,
    pub what: String,
    pub bytes: u64,
    pub sha256: String,
}

// ---------------------------------------------------------------------------
// production test

/// What the test jig does to every finished board. Runs unchanged against the
/// simulated device, which is how its fault coverage is measured.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TestPlan {
    pub probes: Vec<Probe>,
    pub steps: Vec<TestStep>,
}

/// A spring contact. `P1`, `P2`.. on the jig.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub name: String,
    pub net: NetId,
    /// Position on the board, component-side coordinates.
    pub at_mm: (f64, f64),
    /// Touches the solder side.
    pub from_below: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestStep {
    pub name: String,
    pub action: TestAction,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum TestAction {
    /// Resistance between two nets with the board unpowered.
    MeasureOhms { from: NetId, to: NetId, min: f64, max: f64 },
    Power { volts: f64, limit_amps: f64 },
    MeasureVolts { net: NetId, min: f64, max: f64 },
    MeasureSupplyAmps { min: f64, max: f64 },
    /// Writes the firmware image through the programming probe.
    Flash { image: String, sha256: String },
    /// Waits for text on the board's serial port.
    Expect { text: String, within_seconds: f64 },
    Send { text: String },
    /// Asks the operator to do or confirm something no probe can see.
    Operator { prompt: String },
}

// ---------------------------------------------------------------------------
// redteam, evolve

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Worked throughout.
    Unharmed,
    /// Misbehaved during the attack and recovered by itself.
    Recovered,
    /// Needs a person: power cycle, reflash.
    Stuck,
    /// A part was driven beyond its absolute maximum.
    Damaged,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttackResult {
    /// `esd +8kV on usb.j shell`
    pub name: String,
    /// `reverse-polarity`, `esd`, `ripple`, `temperature`, `bus`, `power-loss`..
    pub category: String,
    pub verdict: Verdict,
    /// Worst verdict this category may have without failing the run.
    pub tolerated: Verdict,
    /// What broke and by how much.
    pub findings: Vec<Diag>,
    /// Command line that reproduces exactly this attack.
    pub reproduce: String,
    pub waves: Vec<Wave>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RedteamReport {
    pub attacks: Vec<AttackResult>,
    pub seconds: f64,
    pub host_seconds: f64,
}

impl RedteamReport {
    pub fn passed(&self) -> bool {
        self.attacks.iter().all(|a| a.verdict <= a.tolerated)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvolveReport {
    /// Names of the goals, parallel to `Candidate::scores`.
    pub goals: Vec<String>,
    /// What the source says now.
    pub baseline: Candidate,
    /// Candidates no other candidate beats on every goal, best first.
    pub front: Vec<Candidate>,
    pub evaluated: usize,
    pub host_seconds: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// Part path and chosen value.
    pub choices: Vec<(String, Quantity)>,
    pub scores: Vec<f64>,
    /// Meets every hard constraint and passes every scenario.
    pub feasible: bool,
}

// ---------------------------------------------------------------------------

/// Everything one command found out, as `--json` prints it and as MCP returns
/// it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
}

impl Summary {
    pub fn of(diags: &crate::Diags) -> Self {
        Summary {
            errors: diags.count(Severity::Error),
            warnings: diags.count(Severity::Warning),
            notes: diags.count(Severity::Note),
        }
    }
}
