//! What the stages report. Plain data: the CLI prints it, the viewer draws it,
//! agents read it as JSON. Part, pin and net references are indices into the
//! [`Design`](crate::Design) the report was made from.

use crate::{Action, Ask, CopperName, Diag, Expectation, NetId, PartId, PinRef, Quantity, Range, Severity, Sourcing, Span, Unit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    /// For everyday runs and for searching: millivolts.
    #[default]
    Fast,
    /// The same equations with tighter tolerances, and every pulse. For attacks and the final word.
    Exact,
    /// The tolerances of `Exact`, but a bridge with a coil or a motor behind it goes by the mean of its
    /// period, as in `Fast`. For the final word on circuits with such a bridge, whose pulses are too many.
    Fine,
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

impl SimReport {
    /// Without the parts and nets behind the first so many: of a device that got some for this run, as if it had none.
    pub fn without_what_was_added(&mut self, parts: usize, nets: usize) {
        let end = |e: &mut End| {
            e.amps.truncate(parts);
            e.watts.truncate(parts);
            e.volts.truncate(nets);
        };
        for n in &mut self.nodes {
            n.parts.truncate(parts);
            n.nets.truncate(nets);
            n.end.iter_mut().for_each(end);
            for a in &mut n.airs {
                a.parts.truncate(parts);
                end(&mut a.end);
            }
            n.busy.iter_mut().chain(n.airs.iter_mut().flat_map(|a| &mut a.busy)).for_each(|b| b.truncate(parts));
            n.waves.retain(|w| w.net < nets);
            n.laborious.take_if(|l| {
                l.bridges.retain(|p| *p < parts);
                l.net >= nets
            });
        }
    }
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
    /// When each line of that was complete. Without an end the last one counts from
    /// its last letter on.
    #[serde(default)]
    pub lines: BTreeMap<String, Vec<f64>>,
    pub log: Vec<LogLine>,
    pub supply: SupplyUse,
    /// Per part, parallel to `Design::parts`.
    pub parts: Vec<PartStress>,
    /// Average amperes of every part, parallel to `parts`, in the seconds in which one of them
    /// or all together took clearly more than over the whole scenario: what flows at one time.
    #[serde(default)]
    pub busy: Vec<Vec<f64>>,
    /// The averages over the end of the scenario, when a device that sleeps has come to rest. Not there if nobody
    /// looked for it.
    #[serde(default)]
    pub end: Option<End>,
    /// The stretches of a scenario that says how fast the air goes, in the order of time. Not there if it stands still.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub airs: Vec<Aired>,
    /// Of the parts that are a battery, in the order of the parts.
    #[serde(default)]
    pub batteries: Vec<BatteryUse>,
    /// Every digital, analog and supply pin of real parts that is on a net.
    pub pins: Vec<PinStress>,
    /// Pins of controllers which the firmware has driven high and to which nothing is connected.
    #[serde(default)]
    pub nowhere: Vec<PinRef>,
    /// Inputs of controllers that hung between the levels while the chip slept.
    #[serde(default)]
    pub hanging: Vec<PinRef>,
    /// Per net, parallel to `Design::nets`.
    pub nets: Vec<NetStress>,
    pub frames: Vec<Frame>,
    /// Of the parts whose models say how warm they are, in the order of the parts.
    #[serde(default)]
    pub warmth: Vec<Warmth>,
    /// Pins that firmware has taken away from the debugger, as it is at the end.
    #[serde(default)]
    pub undebugged: Vec<Misused>,
    /// Pins that firmware has given a level and that were never an output.
    #[serde(default)]
    pub unseen: Vec<Misused>,
    /// Of the field-effect transistors that are parts of their own: volts and amperes at once, by the width of the window.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strains: Vec<Strain>,
    /// Memory that was erased or written, the places that were written last.
    #[serde(default)]
    pub worn: Vec<Wear>,
    /// One for each controller that has firmware, in the order of the parts.
    pub firmware: Vec<FirmwareUse>,
    pub waves: Vec<Wave>,
    /// What converters have told, by pin, if somebody asked for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<Readings>,
    /// From where on a reading is the first one, the second one, and so on, in the order of time; with the readings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Event>,
    /// Numbers of converters and events beyond those that are kept.
    #[serde(default)]
    pub unread: u64,
    /// Only of the small form of a board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<Tried>,
    /// Only where a usual processor needs longer for it than the device itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laborious: Option<Laborious>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silent: Vec<Silence>,
}

/// What the small form of a board says of the range for which it holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tried {
    /// The most that was taken from each supply on the average of a millisecond or longer, A.
    pub amps: Vec<(NetId, f64)>,
    /// The first time that it left what it had been tried with.
    pub left: Option<Left>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    /// Seconds since the scenario began.
    pub at: f64,
    pub net: NetId,
    /// Whether `number` is what was taken from the net, A, and not its voltage, V.
    pub taken: bool,
    pub number: f64,
}

/// Chips that had a supply and took nothing at all from it, and sources that gave nothing, while a promise of a small
/// current was looked at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Silence {
    /// The expectation as written, and the current that was seen, A.
    pub text: String,
    pub amps: f64,
    pub parts: Vec<PartId>,
}

/// The circuit within a device that is the most work to simulate: nets and parts whose voltages have to be found together.
/// Counted, not timed, so it is the same on every machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laborious {
    /// The one with the most pins.
    pub net: NetId,
    /// Parts in it that switch.
    pub bridges: Vec<PartId>,
    /// Of the work of all circuits of the device.
    pub share: f64,
    /// Seconds that a usual processor needs for a second of it, about.
    pub pace: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatteryUse {
    pub part: PartId,
    /// What a full one holds, A s.
    pub coulombs: f64,
    /// Share of that at the end of the scenario.
    pub left: f64,
    /// Mean over the scenario, and over its [`End`]. A current that comes back counts like one that is drawn.
    pub amps: f64,
    pub at_end: f64,
    /// It is fuller at the end of the scenario than when [`End`] began.
    pub charged: bool,
}

impl BatteryUse {
    /// Seconds that a full one lasts at the mean of the scenario; not of one that is charged or gives nothing.
    pub fn lasts(&self) -> Option<f64> {
        (!self.charged && self.amps > 0.0 && self.coulombs > 0.0).then(|| self.coulombs / self.amps)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct End {
    /// How long it is.
    pub seconds: f64,
    /// Per part, as [`PartStress::avg_amps`].
    pub amps: Vec<f64>,
    /// Per part, as [`PartStress::avg_watts`].
    #[serde(default)]
    pub watts: Vec<f64>,
    /// Per net.
    pub volts: Vec<f64>,
}

/// What was taken and made while the air went along the board with one speed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aired {
    /// Seconds since the scenario began, and how long it is.
    pub at: f64,
    pub seconds: f64,
    /// m/s
    pub speed: f64,
    /// Per part. `second_amps` and `second_watts` are 0 if there is no whole second.
    pub parts: Vec<AirLoad>,
    /// As [`NodeReport::busy`].
    pub busy: Vec<Vec<f64>>,
    /// Of its last second, or of its second half if that is shorter; without the voltages.
    pub end: End,
}

/// As the fields of the same names of [`PartStress`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AirLoad {
    pub avg_amps: f64,
    pub avg_watts: f64,
    pub second_amps: f64,
    pub second_watts: f64,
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

/// Temperature that the model of a part has told, C.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Warmth {
    pub part: PartId,
    /// The last one.
    pub now_c: f64,
    pub min_c: f64,
    pub max_c: f64,
}

/// What a converter has told of the voltage at a pin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Readings {
    pub pin: PinRef,
    /// Scenario time in s, and the number, in steps of the full resolution.
    pub codes: Vec<(f64, u32)>,
}

/// Something after which the control of a bridge goes another way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Scenario time, s.
    pub at: f64,
    pub what: EventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// The scenario does this, by a number that is the same in every run of it.
    Asked(u64),
    /// The same, outside and from one moment to the next: a wire, a load, a knob.
    Jolted(u64),
    /// The firmware begins to let the bridge pulse.
    Pulses,
    /// It sets the gates of the bridge, one bit each, and leaves them so.
    Gates(u64),
}

/// A pin with which firmware does something that does not go well, and since when.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Misused {
    pub pin: PinRef,
    /// Seconds from the start of the chip.
    pub after: f64,
}

/// The window of so many seconds in which most heat came into the channel of a transistor, with windows of 0.1, 0.2, 0.4 .. 102.4 ms. Not there
/// for a width in which that was less than 1 mW, nor while a bridge stands for the mean of its pulses. A run in the small form has none.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strain {
    pub part: PartId,
    /// Which element of the part.
    pub element: usize,
    pub seconds: f64,
    pub joules: f64,
    /// From drain to source, averaged by the heat: `joules / seconds / volts` are the amperes that belong to them.
    pub volts: f64,
    /// Seconds of the scenario at which the window begins.
    pub from: f64,
}

/// A piece of memory that every erase or write of it wears.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wear {
    pub part: PartId,
    /// Its first address, as the part counts them, and its size.
    pub at: u32,
    pub bytes: u32,
    pub times: u64,
    /// So many its datasheet promises.
    pub cycles: f64,
    /// The latest four times, in seconds of the scenario; those that there were not are the oldest.
    pub last: [f64; 4],
}

/// Sum over the simulated power sources that feed the device, or over all if none leads to a supply of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SupplyUse {
    pub avg_amps: f64,
    /// Largest magnitude, over 1 us.
    pub peak_amps: f64,
    /// When that was, in seconds of the scenario, and as exact as a step of the solver.
    #[serde(default)]
    pub peak_at: f64,
    pub joules: f64,
    /// Average over the worst second of a whole scenario. 0 where nobody looked second by second.
    #[serde(default)]
    pub second_amps: f64,
}

/// Electrical load on a part. Volts and amperes belong to its first element, or,
/// for a part with a behavioural model, to its supply. Watts are the heat of
/// everything inside it, protection of its pins included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartStress {
    pub avg_amps: f64,
    /// Largest magnitude, over 1 us.
    pub peak_amps: f64,
    pub peak_volts: f64,
    pub avg_watts: f64,
    /// Over 1 us.
    pub peak_watts: f64,
    /// Averages over the worst second of a whole scenario: what the part has to bear, however
    /// quiet the rest was. 0 where nobody looked second by second.
    #[serde(default)]
    pub second_amps: f64,
    #[serde(default)]
    pub second_watts: f64,
    /// Of a capacitor with a resistance: the heat that goes on, as each of three parts of the run in a row had it at least.
    /// One discharge is over before the third. `None` where nobody looked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasting_watts: Option<f64>,
    /// Heat in the worst 20 ms or less than that, for parts that bear a surge and for transistors: no shorter pulse gave more. 0 where
    /// nobody looked.
    #[serde(default, skip_serializing_if = "nothing")]
    pub burst_joules: f64,
    /// Of an upper transistor: how it conducted together with the lower one below it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub together: Option<Together>,
    /// Of a transistor whose gate nothing held for a while.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loose: Option<Loose>,
    /// Between gate and source of a transistor whose package has a limit for that, or between base and emitter, either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_volts: Option<f64>,
    /// Of a part of several transistors, diodes or contacts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
}

/// The most that one of the elements beside the first of a part had. Each number may be of another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Beside {
    pub avg_amps: f64,
    /// Over 1 us.
    pub peak_amps: f64,
    pub peak_volts: f64,
    /// Average over the worst second of a whole scenario. 0 where nobody looked second by second.
    #[serde(default)]
    pub second_amps: f64,
}

/// The longest time in which nothing held a gate; if the transistor conducted in one of them, of these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loose {
    pub from: f64,
    pub seconds: f64,
    /// From source to gate and from source to drain at the end of it.
    pub volts: f64,
    pub across: f64,
    /// It conducted all this time.
    pub on: bool,
}

/// Two transistors one above the other between a supply and ground that both conducted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Together {
    /// The part of the lower one.
    pub with: PartId,
    pub times: u64,
    /// The longest time, and what flowed through both on the average of it.
    pub seconds: f64,
    pub amps: f64,
    /// Heat of all of them, spread over the whole scenario.
    pub watts: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinStress {
    pub pin: PinRef,
    /// From the ground of the part, as its datasheet counts. If that is not the ground of the device,
    /// this is what the extremes of both nets prove, and there may have been more between them.
    pub min_volts: f64,
    pub max_volts: f64,
    /// Largest excursion above the pin's own supply (negative: stayed below).
    pub over_supply_volts: f64,
    /// Largest current the pin itself drove, either way.
    pub drive_amps: f64,
    /// Peak current and total charge forced through the pin's protection.
    pub clamp_amps: f64,
    pub clamp_coulombs: f64,
    /// Largest current through the protection that lasted, averaged over 1 ms.
    pub clamp_sustained_amps: f64,
    /// How often the voltage left the guaranteed level, below `vih` while the
    /// input read high or above `vil` while it read low, and came back without the
    /// input switching.
    pub doubtful: u64,
    /// Whether the part ever drove its net here or pulled it to a side.
    #[serde(default)]
    pub held: bool,
    /// What the model of the part has read here, if it did.
    #[serde(default)]
    pub read: Option<Read>,
}

/// How far from what a part reads at one pin the closest is that it reads at another net at the same moment, or
/// ground: the moment at which that was most.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Read {
    /// V
    pub apart: f64,
    /// None for ground.
    pub from: Option<PinRef>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetStress {
    pub min_volts: f64,
    pub max_volts: f64,
    /// The same of what lasted for 10 ns.
    #[serde(default)]
    pub held_min_volts: f64,
    #[serde(default)]
    pub held_max_volts: f64,
    pub avg_volts: f64,
    pub final_volts: f64,
    /// Logic transitions seen by the first input on the net.
    pub edges: u64,
    /// Those of them that it made by itself, swinging until it came to rest, beside the one that was meant.
    #[serde(default)]
    pub swings: u64,
    /// Slowest edges, 30 % to 70 % of the swing. 0 without a complete one.
    pub rise_seconds: f64,
    pub fall_seconds: f64,
    /// Levels between edges at their worst: the lowest high, the highest low.
    pub lowest_high: Option<f64>,
    pub highest_low: Option<f64>,
    /// For a supply net: when it first stayed within 5 % of its nominal voltage
    /// for 1 ms, and its extremes since.
    pub settled_at: Option<f64>,
    pub settled_min_volts: f64,
    pub settled_max_volts: f64,
    /// Of a shaft: its highest speed in either direction, rad/s. 0 for what does not turn.
    #[serde(default)]
    pub fastest: f64,
    /// Outputs drove it against each other for longer than it takes them to take turns.
    #[serde(default)]
    pub fight: Option<Fight>,
}

/// One output drove a net high while another one drove it low.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub times: u64,
    /// In all, seconds.
    pub seconds: f64,
    /// Of the longest time: its seconds, its beginning, the two outputs, and at its end the voltage of the
    /// net and what flowed from one output to the other.
    pub longest: f64,
    pub from: f64,
    pub high: PinRef,
    pub low: PinRef,
    pub volts: f64,
    pub amps: f64,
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

impl Frame {
    /// The pixels as bytes. None when their number does not fit the size.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let bytes = crate::base64::decode(&self.pixels)?;
        (bytes.len() == self.width as usize * self.height as usize * usize::from(self.channels)).then_some(bytes)
    }
}

/// So many moments a report names at which a watchdog has reset a chip.
pub const BITES_TOLD: usize = 4;

/// How long a core has executed without a rest in between, once it has rested for the first time: a loop that is late
/// for its own beat shows here, while the share of busy time hardly changes. An interrupt that wakes it for a moment
/// counts by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Restless {
    /// Seconds, 0 if it has always rested or never.
    pub longest: f64,
    /// When that began.
    pub at: f64,
    /// How many were longer than half of that, itself among them; it is counted by classes, so that a few of up to a
    /// quarter may be in it.
    pub times: u64,
    /// The longest of all others.
    pub other: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FirmwareUse {
    /// The controller it runs on.
    pub chip: PartId,
    /// Share of time the core was executing, 0..1.
    pub busy: f64,
    #[serde(default)]
    pub restless: Restless,
    pub instructions: u64,
    pub flash_bytes: u32,
    pub flash_total: u32,
    /// Static data plus deepest stack seen.
    pub ram_bytes: u32,
    pub ram_total: u32,
    pub stack_bytes: u32,
    /// Whether it ever started a watchdog of the chip.
    #[serde(default)]
    pub watched: bool,
    /// How often one has reset the chip because the program did not feed it.
    #[serde(default)]
    pub bites: u32,
    /// When: the first ones, and in the last place the last one.
    #[serde(default)]
    pub bitten: [f64; BITES_TOLD],
}

/// Voltage over time, thinned out so that connecting the points stays within a
/// pixel of the truth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wave {
    pub net: NetId,
    /// `(seconds, volts)`
    pub points: Vec<(f64, f64)>,
    /// Where a long recording had to be thinned out much more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulses: Option<Pulses>,
}

/// Stretches of a wave of which little is left: for every step of time one pulse with
/// the lowest, the highest and the mean voltage of the truth. They lie away from the
/// beginning, from steps of the scenario, from faults and from verdicts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pulses {
    /// Seconds a pulse stands for at most.
    pub step: f64,
    /// Number of the first point of every stretch and of the one behind its last.
    pub stretches: Vec<(usize, usize)>,
}

impl Wave {
    pub fn new(net: NetId, points: Vec<(f64, f64)>) -> Wave {
        Wave { net, points, pulses: None }
    }

    fn stretches(&self) -> &[(usize, usize)] {
        self.pulses.as_ref().map_or(&[], |p| &p.stretches)
    }

    /// What is as good as the truth: everything but the stretches of pulses. Each piece
    /// comes with the number of its first point.
    pub fn pieces(&self) -> impl Iterator<Item = (usize, &[(f64, f64)])> {
        let from = std::iter::once(0).chain(self.stretches().iter().map(|s| s.1));
        let to = self.stretches().iter().map(|s| s.0).chain([self.points.len()]);
        from.zip(to).map(|(from, to)| (from, &self.points[from..to]))
    }

    /// First and last moment of every stretch of pulses.
    pub fn gaps(&self) -> impl Iterator<Item = (f64, f64)> {
        self.stretches().iter().map(|(from, to)| (self.points[*from].0, self.points[to - 1].0))
    }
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
    /// How fast the air goes along the board, m/s. 0: it stands still.
    #[serde(default, skip_serializing_if = "nothing")]
    pub air: f64,
    /// What currents turn into heat in the copper itself; not counted before there was this field.
    #[serde(default)]
    pub copper_watts: f64,
    pub cell_mm: f64,
    pub columns: usize,
    pub rows: usize,
    /// Board temperature per cell, row 0 at the bottom edge.
    pub board_c: Vec<f32>,
    pub parts: Vec<PartHeat>,
    /// One for each heat sink of the board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sinks: Vec<SinkHeat>,
    /// Relative mismatch between heat produced and heat given off; tells how
    /// far the solver converged.
    pub imbalance: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SinkHeat {
    pub sink_c: f64,
    /// What comes out of the board into it.
    pub watts: f64,
    /// Parts whose bodies or leads keep it off the board.
    pub in_the_way: Vec<PartId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartHeat {
    pub part: PartId,
    pub watts: f64,
    /// Board under the part.
    pub board_c: f64,
    /// Its hottest place.
    pub junction_c: f64,
    pub limit_c: Option<f64>,
    /// Where the limit is one of the air around the part: how warm it would be by all heat but its own, which its maker has
    /// counted. None where its hottest place counts, or stays well below that limit anyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_own_c: Option<f64>,
}

impl PartHeat {
    /// What its limit is held against.
    pub fn judged_c(&self) -> f64 {
        self.without_own_c.unwrap_or(self.junction_c)
    }
}

/// What a scenario does to the board of which the designer says that it happens once in a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seldom {
    pub scenario: String,
    /// So long its load lasts, and so long it is until it may come again.
    pub seconds: f64,
    pub every: f64,
    /// At its end, on a board that was at rest under the usual heat.
    pub thermal: ThermalReport,
}

/// Heat of the scenarios in which the air goes along the board with this speed, each with the air that it has itself. The
/// speed is what the author says: nobody has computed or measured it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wind {
    /// m/s
    pub air: f64,
    pub scenarios: Vec<String>,
    pub thermal: ThermalReport,
    /// As those of [`PhysicsReport`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasting: Option<ThermalReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endurance: Option<Endurance>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seldom: Vec<Seldom>,
    /// If the air stood still and the load of `thermal` went on for good, and how soon after the air has stopped that is too hot.
    pub without: ThermalReport,
    pub until: Endurance,
}

/// Still air in a scenario in which it goes at other times: a load that lasts as long as it does there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calm {
    pub scenario: String,
    /// Seconds since the scenario began, and how long it is.
    pub at: f64,
    pub seconds: f64,
    /// Speed of the air before it, m/s. 0: the scenario begins with it.
    pub after: f64,
    /// The load before it would be too hot in still air, and the scenario ends with this stretch: it shows what the device does then.
    pub shown: bool,
    /// The warmest that it can have got.
    pub thermal: ThermalReport,
}

/// Seconds from the usual load to the limit, for everything that would pass it if the worst second
/// went on for good.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Endurance {
    pub parts: Vec<(PartId, f64)>,
    pub board: Option<f64>,
}

/// Two nets where they are closest for the voltage between them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    pub nets: (NetId, NetId),
    pub layer: CopperName,
    /// Millimetres.
    pub at: (f64, f64),
    /// Between two pads, which no mask covers.
    pub bare: bool,
    pub gap_mm: f64,
    /// The largest voltage between them lies between these two: the runs tell the extremes of each
    /// net, not whether they came at the same time.
    pub least_volts: f64,
    pub most_volts: f64,
}

/// Averages of the magnitude; the heat of a contact goes by the square, which is no less.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactLoad {
    pub pin: PinRef,
    /// Over the worst scenario, and over the worst second, which is no less.
    pub amps: f64,
    pub second_amps: f64,
    /// `max` of the pin.
    pub max_amps: f64,
    /// Several contacts may share it, and nobody knows how.
    pub assumed: bool,
}

/// How much copper a net needs for what flows in it, known before there is a layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Demand {
    pub net: NetId,
    /// All that flows in it at one time: no place carries more.
    pub amps: f64,
    /// So wide a track on the component side carries that without a finding. In a layer whose
    /// copper is thinner it has to be wider by as much.
    pub width_mm: f64,
    /// So many of the vias that `rules` state carry it side by side.
    pub vias: u32,
    /// The same width for the way to each pin alone, where it needs more than a usual track.
    pub pins: Vec<(PinRef, f64)>,
}

/// Voltage lost in the copper of a supply net, or what flows in a signal net that carries much.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RailDrop {
    pub net: NetId,
    pub amps: f64,
    pub worst_volts: f64,
    /// The pin that sees it.
    pub at: PinRef,
    /// Of the pins that state a least `operating` voltage the one that keeps least
    /// above it, and the volts lost on the way there.
    pub tightest: Option<(PinRef, f64)>,
    /// Highest current per track width, A/mm, and all current of the net in the
    /// scenario that brings it about.
    pub amps_per_mm: f64,
    pub dense_amps: f64,
    /// Where that copper is, in millimetres on the board.
    #[serde(default)]
    pub dense_at: Option<(CopperName, f64, f64)>,
    /// The same in the worst second of a scenario, where that is more. 0 where it is not.
    #[serde(default)]
    pub second_per_mm: f64,
    #[serde(default)]
    pub second_amps: f64,
    #[serde(default)]
    pub second_at: Option<(CopperName, f64, f64)>,
    /// The via that carries most for its size, and the same in the worst second where that is more.
    #[serde(default)]
    pub via: Option<ViaLoad>,
    #[serde(default)]
    pub second_via: Option<ViaLoad>,
    /// Kelvin above the room where the copper of this net gets warmest by all currents of the board, if
    /// that has been solved: only where the net by itself, on bare laminate, would get warm. The parts
    /// give no heat then. And the same if the worst second lasted.
    #[serde(default)]
    pub solved_kelvin: Option<f64>,
    #[serde(default)]
    pub second_solved_kelvin: Option<f64>,
    #[serde(default)]
    pub paths: Paths,
}

/// What ground carries by what the source states, where the scenarios bring less.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaidOfGround {
    /// All of it.
    pub amps: f64,
    /// Of the ways that it may take the one that warms the copper most, which may be a part of it.
    pub rail: RailDrop,
    /// What they bring; 0 where that is no more than any track carries.
    pub seen_amps: f64,
}

/// What a via carries.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViaLoad {
    /// Its middle on the board, millimetres.
    pub at: (f64, f64),
    pub drill_mm: f64,
    pub amps: f64,
}

/// What an amplifier gets to see of a resistor through which a current is measured.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShuntReport {
    pub shunt: PartId,
    /// Where the voltage is taken, one pin on either side.
    pub taps: [PinRef; 2],
    pub ohms: f64,
    /// Average through it in the scenario in which it carries most.
    pub amps: f64,
    /// Volts that the copper between the resistor and the taps adds to `amps x ohms`; negative
    /// where currents of others take some away.
    pub extra_volts: f64,
}

impl ShuntReport {
    /// By which share of itself the current is measured too large, or too small if negative.
    pub fn error(&self) -> f64 {
        self.extra_volts / (self.amps * self.ohms)
    }
}

/// The loop of a power stage in which current stops within nanoseconds: two switches in series
/// between a supply and ground and the capacitors beside them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotLoop {
    pub high: PartId,
    pub low: PartId,
    pub capacitors: Vec<PartId>,
    pub supply_volts: f64,
    /// None where no copper closes the loop.
    pub henries: Option<f64>,
    /// The largest current of the two in any run, over 1 us.
    pub amps: f64,
    /// None where nothing is known of the current or of what drives the gates.
    pub peak: Option<PeakVolts>,
    /// The peak if all parts were as flat as copper, where `peak` is above the limit.
    pub least_volts: Option<f64>,
}

/// The highest voltage across a transistor after it turned off.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeakVolts {
    pub part: PartId,
    /// In which its current falls to nothing.
    pub seconds: f64,
    pub volts: f64,
    pub limit_volts: f64,
}

/// How the current of a net got to its pins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paths {
    /// From the source of a supply to what it feeds.
    #[default]
    Fed,
    /// Between pins of which nobody knows which one feeds the others: `at` is measured
    /// against the one that carries most.
    Through,
    /// The same, and how it divides among them is an assumption.
    Assumed,
}

/// Edge quality of a digital net, measured in simulation, 30 % to 70 %.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeReport {
    pub net: NetId,
    pub rise_seconds: f64,
    pub fall_seconds: f64,
    /// What the interface standard allows, when there is one.
    pub limit_seconds: Option<f64>,
    /// Lowest high level and highest low level, against the receiver's
    /// thresholds. None where no run has shown such a level while the supplies were there.
    #[serde(default)]
    pub high_margin_volts: Option<f64>,
    #[serde(default)]
    pub low_margin_volts: Option<f64>,
    /// Edges of the worst run that it made by itself, swinging until it came to rest.
    #[serde(default)]
    pub swings: u64,
}

impl EdgeReport {
    /// The smaller one of both margins, V.
    pub fn least_margin(&self) -> Option<f64> {
        self.high_margin_volts.into_iter().chain(self.low_margin_volts).reduce(f64::min)
    }
}

/// Rough estimate of the far field at 3 m from loop area and edge rate. An early
/// warning, not a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmissionReport {
    pub net: NetId,
    pub hertz: f64,
    pub dbuv_per_m: f64,
    pub limit_dbuv_per_m: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PhysicsReport {
    pub thermal: Option<ThermalReport>,
    /// The same if the worst second of every part went on for good. None where no part has a
    /// second that is clearly worse than its scenario.
    #[serde(default)]
    pub lasting: Option<ThermalReport>,
    /// How soon that is too hot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endurance: Option<Endurance>,
    /// Ten minutes after the load of `lasting` came to a board at rest under the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ten_minutes: Option<ThermalReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seldom: Vec<Seldom>,
    /// One for each speed of the air that a scenario names, the slowest first. All of the above is about still air.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winds: Vec<Wind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calms: Vec<Calm>,
    pub rails: Vec<RailDrop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said_of_ground: Option<SaidOfGround>,
    /// What flowed at most in each net for which the source states a current.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stated: Vec<StatedCurrent>,
    /// Large currents that come onto the board at no contact, so that nobody can tell their way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_nowhere: Vec<FromNowhere>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shunts: Vec<ShuntReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hot_loops: Vec<HotLoop>,
    /// Nets with many volts between them that come close to each other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spacings: Vec<Spacing>,
    /// Contacts of connectors that carry more than half of what they may.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<ContactLoad>,
    pub edges: Vec<EdgeReport>,
    pub emissions: Vec<EmissionReport>,
}

impl PhysicsReport {
    /// The board as it is with its hottest part, in still air or in moving air.
    pub fn warmest(&self) -> Option<&ThermalReport> {
        let hottest = |t: &ThermalReport| t.parts.iter().map(|p| p.junction_c).fold(t.inside_c, f64::max);
        let all = self.thermal.iter().chain(self.winds.iter().map(|w| &w.thermal));
        all.reduce(|a, b| if hottest(b) > hottest(a) { b } else { a })
    }
}

/// A net that is made for a current, and the runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatedCurrent {
    pub net: NetId,
    pub amps: f64,
    /// The most in any scenario, or in one second of it, and in which. None where no run tells what
    /// flows in the net.
    pub seen: Option<(f64, String)>,
}

/// A supply of the outside world on a net of the board that has no connector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FromNowhere {
    pub net: NetId,
    /// Of the part outside.
    pub pin: PinRef,
    /// The most in any scenario, or in one second of it.
    pub amps: f64,
}

// ---------------------------------------------------------------------------
// fab

/// What it takes to build `quantity` devices at the reference factory.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CostReport {
    pub quantity: u32,
    pub lines: Vec<BomLine>,
    /// Parts for one device, smallest orders included.
    pub parts_usd: f64,
    /// Everything that is not a part, for one device: board, assembly, enclosure,
    /// screws.
    pub extras: Vec<CostItem>,
    /// One device, without shipping, customs and taxes.
    pub total_usd: f64,
    /// Pieces and price of one device where `limits { cost .. from .. }` asks for another number of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judged: Option<(u32, f64)>,
    /// Oldest date among the prices used.
    pub as_of: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BomLine {
    /// Reference designators, natural order. `U3-1` is the first accessory of U3.
    pub refdes: Vec<String>,
    pub value: Option<Quantity>,
    pub description: String,
    /// Name of the land pattern; empty for an accessory.
    pub footprint: String,
    pub source: Sourcing,
    /// Pieces per device.
    pub count: u32,
    /// Pieces to order for all devices, at least the smallest order.
    pub buy: u32,
    pub unit_usd: Option<f64>,
    /// Price of all `buy` pieces.
    pub usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CostItem {
    pub what: String,
    /// For one device.
    pub usd: f64,
    /// How the number came about, and from which day it is.
    pub basis: String,
    /// The same in Chinese.
    #[serde(default)]
    pub basis_zh: String,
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

/// What the test jig does to every finished board. The same plan runs against the
/// simulated device, which is how its fault coverage is measured; see "Production
/// test" in docs/ARCHITECTURE.md.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TestPlan {
    pub probes: Vec<Probe>,
    pub serial: Option<SerialPort>,
    /// The serial port that the board has by itself over USB, where the test talks through that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb: Option<UsbPort>,
    /// Plugs that the jig puts into connectors of the board. A net that one of them has is touched there and
    /// not on the board, so that a joint of the connector which is not soldered shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugs: Vec<JigPlug>,
    pub steps: Vec<TestStep>,
    /// What one good board costs a person who reads the meters by eye.
    #[serde(default)]
    pub seconds: f64,
    /// What this board does not let the jig do, and what that costs (`Q` codes).
    #[serde(default)]
    pub notes: Vec<Diag>,
    /// What somebody measures beside the jig before the first board.
    #[serde(default)]
    pub around: Vec<Around>,
    /// Numbers that have to agree with it.
    #[serde(default)]
    pub compared: Vec<Compared>,
    /// Mistakes after which a board reads as a good one at every net, touched or not, and does all that the
    /// scenarios tell of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<Fault>,
}

/// A plug with a wire at each of its contacts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JigPlug {
    pub part: PartId,
    /// Pins of the connector through which the jig touches these nets.
    pub wires: Vec<(usize, NetId)>,
}

/// Something about the place where boards are tested that changes what they say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Around {
    /// Of the stimulus that stands for it.
    pub name: String,
    pub unit: Unit,
    /// What the test was worked out for, if nobody knows better.
    pub usual: f64,
    /// Within this good boards pass.
    pub range: Range,
    pub ask: Ask,
}

/// A number in the text of an `Expect` step that follows what is around the board. Its
/// range there allows for everything that may be around.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Compared {
    pub step: usize,
    /// Index in the `numbers` of that step.
    pub number: usize,
    /// Where it has to lie if everything around is as usual.
    pub range: Range,
    /// By how much it grows with each of [`TestPlan::around`].
    pub slopes: Vec<f64>,
}

impl Compared {
    /// Where it has to lie with these values around the board.
    pub fn with(&self, around: &[Around], values: &[f64]) -> Range {
        let shift: f64 = self.slopes.iter().zip(around).zip(values).map(|((slope, a), v)| slope * (v - a.usual)).sum();
        Range::new(self.range.min + shift, self.range.max + shift)
    }
}

/// A socket of the board through which a computer finds a serial port. The cable is in it during the whole
/// test, without its 5 V: the jig feeds the board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbPort {
    /// The part of the harness for which the computer beside the jig stands.
    pub computer: PartId,
    /// Name of the socket, as it is printed beside it.
    pub plug: String,
}

/// Where the jig listens to and talks to the firmware, from `Power` on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerialPort {
    /// Net on which the board sends.
    pub tx: NetId,
    /// Net on which the board receives, if a contact reaches it.
    pub rx: Option<NetId>,
    pub baud: u32,
    /// A bus of two wires, RS-485 with wire A at `tx` and B at `rx`, or CAN: both ends talk on both.
    #[serde(default)]
    pub pair: bool,
    /// The bytes are no text: what is sent and what is waited for stands as "01 0A FF".
    #[serde(default)]
    pub hex: bool,
    /// A CAN bus of `baud` bits a second: `tx` is its wire H, `rx` its wire L. A line of text is a frame, written as by
    /// candump of can-utils.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can: Option<CanLine>,
}

/// What a CAN bus has beyond a rate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanLine {
    /// Bits a second of the data of CAN FD; 0 where all frames are classic ones.
    pub fast: u32,
    /// The resistor of 120 ohm in the adapter is on, for the board has none between the two wires.
    pub resistor: bool,
}

/// A spring contact. `P1`, `P2`.. on the jig.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub name: String,
    pub net: NetId,
    /// Middle of the pad it touches, in the coordinates of the board.
    pub at_mm: (f64, f64),
    /// Touches the solder side.
    pub from_below: bool,
}

fn at_once(seconds: &f64) -> bool {
    *seconds == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestStep {
    pub name: String,
    pub action: TestAction,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum TestAction {
    /// Resistance between two nets of the unpowered board: `to` is held at 0 V,
    /// `from` is fed from 0.2 V behind 1 kOhm, too little for any junction. A
    /// `max` of [`OPEN_OHMS`] lets everything above `min` pass.
    MeasureOhms {
        from: NetId,
        to: NetId,
        min: f64,
        max: f64,
        /// The reading climbs, for something behind a diode fills: it counts so many seconds after the
        /// contact is made, and at any moment after that. 0 where it stands still at once.
        #[serde(default, skip_serializing_if = "nothing")]
        after_seconds: f64,
        /// A button that somebody holds down meanwhile.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<PartId>,
    },
    /// Resistance between some contacts of the plugs, tied together, and another one or ground, as
    /// [`MeasureOhms`](TestAction::MeasureOhms) has it.
    MeasurePlugs {
        contacts: Vec<PinRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<PinRef>,
        min: f64,
        max: f64,
    },
    /// Volts by which a net of the unpowered board lies below ground while 1 mA is drawn out of it: the drop
    /// of the diodes that lead from ground to it. The voltage of the meter itself where none does.
    MeasureDrop {
        net: NetId,
        min: f64,
        max: f64,
    },
    /// Capacitance between a net of the unpowered board and ground, by the time
    /// the net takes to charge from 0.2 V behind 1 kOhm.
    MeasureFarads {
        net: NetId,
        min: f64,
        max: f64,
    },
    /// Feeds a net and ground, and stays on. Fails when it needs more current.
    Power {
        net: NetId,
        volts: f64,
        limit_amps: f64,
    },
    MeasureVolts {
        net: NetId,
        min: f64,
        max: f64,
    },
    MeasureSupplyAmps {
        min: f64,
        max: f64,
    },
    /// Writes the firmware image through the programming probe. Until then the
    /// chip is blank.
    Flash {
        /// SWIO, or SWDIO.
        net: NetId,
        /// SWCLK, for chips that are written over two wires.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clock: Option<NetId>,
        image: String,
        sha256: String,
    },
    /// Waits for text on the board's serial port, after what earlier steps have
    /// read. Each `{}` in it stands for a number, which has to lie in the range of
    /// the same place in `numbers`; without `numbers` the text is meant literally.
    Expect {
        text: String,
        within_seconds: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        numbers: Vec<Range>,
        /// Texts that fail the board if they have come up by then.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        never: Vec<String>,
    },
    Send {
        text: String,
        /// So long the jig waits first: a board that says nothing by itself does not tell when it has started.
        #[serde(default, skip_serializing_if = "at_once")]
        after_seconds: f64,
        /// More of the same, each so many seconds after `text`: who is commanded over a bus may stop when that falls silent.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<(f64, String)>,
    },
    /// Asks the operator to do or confirm what no probe can: what the simulated
    /// operator does and sees, times counted from the start of the step.
    Operator {
        prompt: String,
        /// The same in Chinese.
        #[serde(default)]
        prompt_zh: String,
        acts: Vec<(f64, Action)>,
        sees: Vec<Expectation>,
        /// Parts that have to be in their places, such as a connector that carries
        /// nothing while the board is in the jig.
        #[serde(default)]
        fitted: Vec<PartId>,
        seconds: f64,
    },
}

fn nothing(seconds: &f64) -> bool {
    *seconds == 0.0
}

/// What a meter calls open, in ohms.
pub const OPEN_OHMS: f64 = 1e9;

/// Mistakes of an assembly line, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fault {
    Missing {
        part: PartId,
    },
    /// Turned by half a turn: a diode, a capacitor with a polarity.
    Reversed {
        part: PartId,
    },
    /// No solder.
    Open {
        pin: PinRef,
    },
    /// Solder between neighbours.
    Bridge {
        a: PinRef,
        b: PinRef,
    },
}

/// What a test plan is worth: every fault, and the first step it fails at. None:
/// a board with this fault passes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coverage {
    pub faults: Vec<(Fault, Option<usize>)>,
    /// For every fault what the failing step reads, or why the board passes.
    #[serde(default)]
    pub reasons: Vec<String>,
    /// Numbers of the faults that leave a device as good as any: solder between two
    /// free pins of chips, or at a pin that ends inside its package. Nothing at a
    /// connector is among them, for whatever is plugged in may need it.
    #[serde(default)]
    pub harmless: Vec<usize>,
    /// Numbers of the faults that no instrument shows, wherever it touches the board. Only somebody who looks
    /// at it can find them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<usize>,
}

impl Coverage {
    /// Share of the faults that are found, 0..1.
    pub fn share(&self) -> f64 {
        let found = self.faults.iter().filter(|(_, step)| step.is_some()).count();
        found as f64 / self.faults.len().max(1) as f64
    }

    /// How many faults an instrument can show at all, and which share of these is found, 0..1.
    pub fn of_visible(&self) -> (usize, f64) {
        let found = self.faults.iter().filter(|(_, step)| step.is_some()).count();
        let visible = self.faults.len() - self.unseen.len() - self.harmless.iter().filter(|i| self.faults[**i].1.is_none()).count();
        (visible, found as f64 / visible.max(1) as f64)
    }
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
    /// Nobody could judge it: it could not be simulated, or no scenario would notice.
    Unknown,
    /// Works, but something stays a little beside what a scenario promises.
    Shifted,
    /// Needs a person: power cycle, reflash.
    Stuck,
    /// Something was driven beyond what its datasheet says it survives.
    Damaged,
}

/// What came to a terminal, or stood on a display that some scenario reads, during an attack and after it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub by: String,
    /// Lines that no undisturbed run of its scenarios has, whatever numbers are in them, each kind once.
    pub new: Vec<String>,
    /// The last line.
    pub last: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttackResult {
    /// `esd +8kV on link.P2`
    pub name: String,
    /// `supply`, `esd`, `miswire`, `bus`, `serial`, `power-loss`, `temperature`,
    /// `operator`, `tolerance` or `stimulus`.
    pub category: String,
    pub verdict: Verdict,
    /// Worst verdict that this attack may have without failing the run.
    pub tolerated: Verdict,
    /// The scenario that judges it, where that is not the one that judges most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judged_by: Option<String>,
    /// Scenarios that were played from their beginning besides, with a device like this.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also_in: Vec<String>,
    /// What the device told its owner, which nobody has judged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Words>,
    /// What broke and by how much.
    pub findings: Vec<Diag>,
    /// When it begins, seconds after the supply came for the first time.
    #[serde(default)]
    pub at: f64,
    /// Command line that reproduces exactly this attack.
    pub reproduce: String,
    pub waves: Vec<Wave>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RedteamReport {
    pub attacks: Vec<AttackResult>,
    pub seconds: f64,
    pub host_seconds: f64,
    /// The scenario that tells whether the device survived, where a finding names no other.
    /// None if there is no such scenario.
    #[serde(default)]
    pub judged_by: Option<String>,
    /// How long that scenario is, s.
    #[serde(default)]
    pub judged_seconds: f64,
    /// Scenarios that would come before that one.
    #[serde(default)]
    pub passed_over: Vec<PassedOver>,
    /// Promises of that scenario which the device keeps from power-up on and not whenever the scenario begins, as a greeting: attacks on a
    /// device at work are not judged by them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after_power_up: Vec<String>,
    /// Loads that are off all through that scenario, and for each the one that shows them at work:
    /// some attacks are made again there.
    #[serde(default)]
    pub at_work: Vec<AtWork>,
    /// Kinds that were asked for by name and of which there is no attack here: about them nothing was proved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nothing_of: Vec<String>,
}

/// A part that takes power in one scenario and next to none in that by which attacks are judged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtWork {
    pub scenario: String,
    pub part: String,
    /// The most that it takes there, averaged over a fiftieth of the scenario.
    pub watts: f64,
    /// When that is, seconds after the scenario begins.
    pub at: f64,
}

/// A scenario that attacks are not judged by although it says more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassedOver {
    pub scenario: String,
    /// Promises that do not count because a dead device keeps them as well. None of them if
    /// such a device, or one whose firmware stands still, was seen to pass all of it.
    pub kept_by_the_dead: Vec<String>,
}

impl AttackResult {
    /// Not so if nobody could judge it, even where that is tolerated.
    pub fn survived(&self) -> bool {
        self.verdict <= self.tolerated && self.verdict != Verdict::Unknown
    }
}

impl RedteamReport {
    pub fn passed(&self) -> bool {
        self.attacks.iter().all(|a| a.verdict <= a.tolerated)
    }

    /// How many attacks nobody could judge.
    pub fn unjudged(&self) -> usize {
        self.attacks.iter().filter(|a| a.verdict == Verdict::Unknown).count()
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
        Summary { errors: diags.count(Severity::Error), warnings: diags.count(Severity::Warning), notes: diags.count(Severity::Note) }
    }
}
