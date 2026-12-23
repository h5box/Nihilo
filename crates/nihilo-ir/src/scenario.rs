//! Scenarios: what happens to the device in a simulated run and what must hold
//! while it does. Written in source next to the hardware, run by `sim`,
//! `evolve` and `redteam` alike.

use crate::{NetId, PartId, Range, Span};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    /// Simulated seconds.
    pub duration: f64,
    pub ambient_c: f64,
    /// Identical devices running side by side. Above one, `chain` says how they
    /// are wired.
    pub nodes: usize,
    /// Virtual serial terminal whose cable is replaced by a link: whatever
    /// node k sends to its terminal arrives as if node k+1's terminal sent it.
    pub chain: Option<PartId>,
    /// Sorted by time.
    pub steps: Vec<Step>,
    pub expects: Vec<Expect>,
    pub origin: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub at: f64,
    /// Which device of a multi-node run. `None` means all of them.
    pub node: Option<usize>,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// Sets a stimulus of a part at once, or linearly over `over` seconds.
    Set { part: PartId, stimulus: String, value: f64, over: f64 },
    /// Sets a stimulus to `value` and back to its previous value after `hold`
    /// seconds.
    Pulse { part: PartId, stimulus: String, value: f64, hold: f64 },
    /// Sends bytes from a virtual terminal.
    Send { part: PartId, bytes: Vec<u8> },
    Ambient { celsius: f64, over: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Expect {
    pub node: Option<usize>,
    pub check: Expectation,
    /// The expectation as written, for reports.
    pub text: String,
    pub origin: Option<Span>,
}

/// Times are absolute simulated seconds inside the scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Expectation {
    /// The terminal received this text no later than `by`.
    Received { part: PartId, text: String, by: f64 },
    /// The terminal never received this text.
    NotReceived { part: PartId, text: String },
    /// The net stays inside the range during the window.
    Volts { net: NetId, range: Range, from: f64, to: f64 },
    /// Average current through a part during the window, amperes.
    Amps { part: PartId, range: Range, from: f64, to: f64 },
    /// Logic transitions per second divided by two during the window.
    Frequency { net: NetId, range: Range, from: f64, to: f64 },
    /// Number of rising edges during the window.
    Pulses { net: NetId, range: Range, from: f64, to: f64 },
    /// The display shows at least `lit` lit pixels at the end.
    Lit { part: PartId, range: Range },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_with_stable_tags() {
        let e = Expectation::Volts { net: 3, range: Range::new(3.2, 3.4), from: 0.0, to: 1.0 };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["kind"], "volts");
        assert_eq!(serde_json::from_value::<Expectation>(v).unwrap(), e);
    }
}
