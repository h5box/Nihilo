//! One process that runs an [`Image`](crate::Image).

use crate::build::Image;
use nihilo_ir::{Design, Diag, Fidelity, NetId, NodeReport, PartId, Scenario, SimReport};

#[derive(Clone, Debug)]
pub struct SessionOptions {
    pub fidelity: Fidelity,
    /// Devices side by side.
    pub nodes: usize,
    /// The terminal through which each device talks to the next.
    pub chain: Option<PartId>,
}

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    pub waves: Vec<NetId>,
    /// Seconds between two looks at each display; one at the end in any case.
    pub frames_every: Option<f64>,
}

/// Something that touches a net from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Injection {
    None,
    Source {
        volts: f64,
        ohms: f64,
    },
    Sine {
        offset: f64,
        amplitude: f64,
        hertz: f64,
        ohms: f64,
    },
    /// A charged capacitor behind a resistor: the usual ESD models.
    Discharge {
        volts: f64,
        farads: f64,
        ohms: f64,
    },
}

/// Everything a session knows. Fits every session of the same image and number
/// of nodes.
#[derive(Clone, Debug)]
pub struct Snapshot {}

pub struct Session {}

impl Session {
    /// Takes all part values from `d`.
    pub fn start(_image: &Image, _d: &Design, _o: &SessionOptions) -> Result<Session, Diag> {
        Err(unbuilt())
    }
    pub fn now(&self) -> f64 {
        0.0
    }
    pub fn run_until(&mut self, _seconds: f64) -> Result<(), Diag> {
        Err(unbuilt())
    }

    /// Scenario time 0 is now. Sets the ambient, forgets statistics, consoles, log
    /// and waves, arms steps and expectations.
    pub fn begin(&mut self, _d: &Design, _sc: &Scenario, _o: &RunOptions) -> Result<(), Diag> {
        Err(unbuilt())
    }
    /// Verdict on every expectation so far, and `report()`.
    pub fn finish(&mut self) -> Result<SimReport, Diag> {
        Err(unbuilt())
    }

    // `node: None` addresses all devices. `over` moves in a straight line.

    pub fn stimulus(&mut self, _node: Option<usize>, _part: PartId, _name: &str, _value: f64, _over: f64) -> Result<(), Diag> {
        Err(unbuilt())
    }
    pub fn pulse(&mut self, _node: Option<usize>, _part: PartId, _name: &str, _value: f64, _hold: f64) -> Result<(), Diag> {
        Err(unbuilt())
    }
    pub fn ambient(&mut self, _node: Option<usize>, _celsius: f64, _over: f64) -> Result<(), Diag> {
        Err(unbuilt())
    }
    pub fn param(&mut self, _node: Option<usize>, _part: PartId, _element: &str, _param: &str, _value: f64) -> Result<(), Diag> {
        Err(unbuilt())
    }
    pub fn send(&mut self, _node: Option<usize>, _part: PartId, _bytes: &[u8]) -> Result<(), Diag> {
        Err(unbuilt())
    }
    /// Touches a net with something from outside: a probe, a short, a spark. Not
    /// the ground net: against itself it cannot be touched.
    pub fn inject(&mut self, _node: Option<usize>, _net: NetId, _what: Injection) -> Result<(), Diag> {
        Err(unbuilt())
    }
    pub fn volts(&mut self, _node: usize, _net: NetId) -> Result<f64, Diag> {
        Err(unbuilt())
    }
    /// Keeps the core from starting, as on a chip nobody has programmed yet. When
    /// released it starts like after power-up.
    pub fn hold_core(&mut self, _node: Option<usize>, _hold: bool) -> Result<(), Diag> {
        Err(unbuilt())
    }

    /// Everything, including what `report` and `finish` return, parameters,
    /// stimuli, injections, steps to come and open windows.
    pub fn snapshot(&mut self) -> Result<Snapshot, Diag> {
        Err(unbuilt())
    }
    pub fn restore(&mut self, _s: &Snapshot) -> Result<(), Diag> {
        Err(unbuilt())
    }
    /// Statistics since the start or the last `reset_stats`.
    pub fn report(&mut self) -> Result<Vec<NodeReport>, Diag> {
        Err(unbuilt())
    }
    pub fn reset_stats(&mut self) -> Result<(), Diag> {
        Err(unbuilt())
    }
}

fn unbuilt() -> Diag {
    Diag::error("S020", "the simulator is not built yet")
}
