//! The `safety` block: the little that has to hold even in a device of which one part is
//! broken. `limits` is the budget of the design and `expect` what the sound device does in
//! one scenario; this is what `nihilo faults` judges by.

use crate::{Action, ElementKind, NetId, PartId, Range, Span};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Safety {
    /// In every scenario, from beginning to end.
    pub always: Vec<Promise>,
    pub demands: Vec<WhenActed>,
    /// Of all that speaks, shines or sounds only these count. Empty: everything does.
    pub told_by: Vec<PartId>,
    /// Scenarios in which the world outside is at fault, by their place in
    /// [`Design::scenarios`](crate::Design::scenarios). They count as a second fault.
    pub accidents: Vec<usize>,
    pub exclude: Vec<Exclusion>,
    /// That nobody is told of a fault with which a second one is dangerous is an error.
    pub second_fault_after_start: bool,
    pub origin: Option<Span>,
}

/// A quantity stays in its range, but for `within` seconds at a stretch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Promise {
    pub what: Promised,
    pub range: Range,
    /// It is about the mean of so many seconds, and not about each moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_of: Option<f64>,
    pub within: f64,
    /// As written.
    pub text: String,
    pub origin: Option<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub enum Promised {
    Volts {
        net: NetId,
    },
    Amps {
        part: PartId,
    },
    Frequency {
        net: NetId,
    },
    /// °C.
    Temperature {
        part: PartId,
    },
    /// Of every part whose temperature is known.
    AnyTemperature,
}

/// What has to hold from `within` after an act on, until the scenario ends or undoes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhenActed {
    pub act: Action,
    pub promises: Vec<Promise>,
    /// The act as written.
    pub text: String,
    pub origin: Option<Span>,
}

/// A fault that cannot happen here, by its name in the list of faults or by the path of a part,
/// which means all of them, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exclusion {
    pub fault: String,
    pub reason: String,
    pub origin: Option<Span>,
}

/// One way in which an element of a part breaks, or a stimulus stays at a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WayToFail {
    /// Element or stimulus.
    pub of: String,
    pub mode: FailureMode,
    /// Its share among the failures of such parts, 0 to 1. It is shown and decides nothing.
    pub share: Option<f64>,
    /// The document that says so, or what happens.
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureMode {
    Open,
    Short,
    Half,
    Double,
    AlwaysOn,
    Through,
    Off,
    Low,
    High,
    StaysOpen,
    StaysClosed,
    /// A stimulus of a harness part that stays at this value.
    StuckAt(f64),
}

impl FailureMode {
    pub const NAMED: [FailureMode; 11] = [
        FailureMode::Open,
        FailureMode::Short,
        FailureMode::Half,
        FailureMode::Double,
        FailureMode::AlwaysOn,
        FailureMode::Through,
        FailureMode::Off,
        FailureMode::Low,
        FailureMode::High,
        FailureMode::StaysOpen,
        FailureMode::StaysClosed,
    ];

    /// Those that an element of this kind has unless its package says otherwise. A chip fails at
    /// its pins, so what only stands in the model of one has none.
    pub fn of(kind: ElementKind) -> &'static [FailureMode] {
        use FailureMode::*;
        match kind {
            ElementKind::Resistor => &[Open, Short, Half, Double],
            ElementKind::Capacitor | ElementKind::Inductor | ElementKind::Diode | ElementKind::Battery | ElementKind::Dcmotor => {
                &[Open, Short]
            }
            ElementKind::Nmos | ElementKind::Pmos | ElementKind::Npn | ElementKind::Pnp => &[Open, AlwaysOn, Through],
            ElementKind::Ldo => &[Off, Through, Low, High],
            ElementKind::Switch => &[StaysOpen, StaysClosed],
            _ => &[],
        }
    }

    /// The word of the source, the report and the command line.
    pub fn name(self) -> &'static str {
        match self {
            FailureMode::Open => "open",
            FailureMode::Short => "short",
            FailureMode::Half => "half",
            FailureMode::Double => "double",
            FailureMode::AlwaysOn => "always-on",
            FailureMode::Through => "through",
            FailureMode::Off => "off",
            FailureMode::Low => "low",
            FailureMode::High => "high",
            FailureMode::StaysOpen => "stays-open",
            FailureMode::StaysClosed => "stays-closed",
            FailureMode::StuckAt(_) => "stuck at",
        }
    }
}
