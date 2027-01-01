//! Scenarios: what happens to the device in a simulated run and what must hold
//! while it does. Written in source next to the hardware, run by `sim`,
//! `evolve` and `redteam` alike.

use crate::{Colors, Design, NetId, PartId, PinRef, Range, Rgb, Span, Unit, format_si};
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
    /// Attacks are judged by this one, whatever others promise.
    #[serde(default)]
    pub judge: bool,
    /// How often it happens at most, where the designer says so. None: it may go on for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seldom: Option<Often>,
    /// How fast the air goes along the board, sorted by time. Nothing: it stands still.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub air: Vec<Air>,
    /// Sorted by time.
    pub steps: Vec<Step>,
    /// Pins that come off, sorted by time. A scenario with any stands in [`Design::torn`](crate::Design::torn).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<Cut>,
    pub expects: Vec<Expect>,
    pub origin: Option<Span>,
}

/// `at 15s cut co2.SDA for 5ms`: from then on, or for so long, the joint of this pin is broken.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub at: f64,
    pub node: Option<usize>,
    pub pin: PinRef,
    pub hold: Option<f64>,
}

impl Cut {
    /// As a scenario says it.
    pub fn told(&self, d: &Design) -> String {
        let hold = self.hold.map(|s| format!(" for {}", format_si(s, Unit::Second))).unwrap_or_default();
        format!("cut {}{hold}", d.pin_path(self.pin))
    }
}

/// `once in 10min "why"`: what no simulation can know, so whoever designs the device answers for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Often {
    /// Seconds from one beginning to the next.
    pub every: f64,
    pub reason: String,
}

/// From `at` on the air goes along the board with this speed. The simulation knows nothing of it, the heat of the board does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Air {
    pub at: f64,
    /// m/s
    pub speed: f64,
}

impl Scenario {
    /// Begin, end and speed of the air of every stretch of the scenario; none if the air stands still all the time.
    pub fn airs(&self) -> Vec<(f64, f64, f64)> {
        let mut out = vec![(0.0, self.duration, 0.0)];
        for a in self.air.iter().filter(|a| a.at < self.duration) {
            let last = out.last_mut().expect("it begins with one");
            if last.2 == a.speed {
                continue;
            }
            if last.0 >= a.at {
                last.2 = a.speed;
            } else {
                last.1 = a.at;
                out.push((a.at, self.duration, a.speed));
            }
        }
        // What is said twice for one moment may leave two of the same speed side by side.
        out.dedup_by(|later, first| {
            later.2 == first.2 && {
                first.1 = later.1;
                true
            }
        });
        if out.iter().any(|a| a.2 > 0.0) { out } else { Vec::new() }
    }

    /// The ambient when it is at its warmest.
    pub fn warmest_c(&self) -> f64 {
        let said = self.steps.iter().filter_map(|s| if let Action::Ambient { celsius, .. } = s.action { Some(celsius) } else { None });
        said.fold(self.ambient_c, f64::max)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub at: f64,
    /// Which device of a multi-node run. `None` means all of them.
    pub node: Option<usize>,
    pub action: Action,
}

/// A stimulus has a base value and at most one pulse on top. While something
/// changes in a straight line, circuit elements bound to it follow continuously.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// Changes the base value of a stimulus at once, or in a straight line over
    /// `over` seconds.
    Set { part: PartId, stimulus: String, value: f64, over: f64 },
    /// Lays `value` over the base for `hold` seconds. A later pulse replaces an
    /// earlier one; afterwards the base counts again.
    Pulse { part: PartId, stimulus: String, value: f64, hold: f64 },
    /// Sends bytes from a virtual terminal.
    Send { part: PartId, bytes: Vec<u8> },
    /// Air around the device. A stimulus called `temperature` follows it until
    /// the first `Set`.
    Ambient { celsius: f64, over: f64 },
    /// The program of a controller stands and no interrupt gets through. Its timers and its watchdogs go on, and any
    /// reset ends it.
    Hang { part: PartId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Expect {
    pub node: Option<usize>,
    pub check: Expectation,
    /// The expectation as written, for reports.
    pub text: String,
    pub origin: Option<Span>,
}

/// Times are seconds since the scenario began. They never lie beyond its end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Expectation {
    /// The end of this text arrived at the terminal between `from` and `by`.
    Received { part: PartId, text: String, from: f64, by: f64 },
    /// It did not during the window.
    NotReceived { part: PartId, text: String, from: f64, to: f64 },
    /// It stands on a display at every look during the window, every 10 ms.
    Stays { part: PartId, text: String, from: f64, to: f64 },
    /// The part reports a fault that has this text in it, for the first time between `from` and `by`. From
    /// `from` on such a fault is no reason any more to fail the scenario.
    Fault { part: PartId, text: String, from: f64, by: f64 },
    /// The net stays inside the range during the window.
    Volts { net: NetId, range: Range, from: f64, to: f64 },
    /// Average current of a part during the window, as in
    /// [`PartStress`](crate::PartStress).
    Amps { part: PartId, range: Range, from: f64, to: f64 },
    /// What the model of the part tells of itself during the window; else what the mean heat of the window
    /// makes of it in the warmest air of the scenario if it goes on like this, by its thermal resistance.
    Temperature { part: PartId, range: Range, from: f64, to: f64 },
    /// The longest time within the window that the program of a controller goes without a rest: from the end of a sleep
    /// or `wfi` to the next. Before its first one nothing counts; without any the promise is broken.
    Busy { part: PartId, range: Range, from: f64, to: f64 },
    /// Half the number of logic transitions during the window divided by its
    /// length. Transitions are those the first input on the net sees; the net
    /// has one.
    Frequency { net: NetId, range: Range, from: f64, to: f64 },
    /// Number of rising edges during the window, counted likewise.
    Pulses { net: NetId, range: Range, from: f64, to: f64 },
    /// So often a light that was dark at one look, every 10 ms, is not at the next.
    Blinks { part: PartId, range: Range, from: f64, to: f64 },
    /// So many pixels of a display are not black at the end, or, with `by`, at
    /// some moment between `from` and then; it is looked at every 10 ms.
    Lit {
        part: PartId,
        range: Range,
        #[serde(default, skip_serializing_if = "at_the_start")]
        from: f64,
        by: Option<f64>,
    },
    /// So many at every look during the window.
    LitThroughout { part: PartId, range: Range, from: f64, to: f64 },
    /// All pixels of a display or of a light have such a colour at the end, or, with
    /// `by`, at some moment between `from` and then; it is looked at as often.
    Color {
        part: PartId,
        range: Colors,
        #[serde(default, skip_serializing_if = "at_the_start")]
        from: f64,
        by: Option<f64>,
    },
    /// They have at every look during the window.
    ColorThroughout { part: PartId, range: Colors, from: f64, to: f64 },
    /// So many points of a display are not as in this picture at the end, or, with `by`, at some moment between `from`
    /// and then; it is looked at as often. How two points are compared says [`Picture`].
    Shows {
        part: PartId,
        picture: Box<Picture>,
        differ: Range,
        #[serde(default, skip_serializing_if = "at_the_start")]
        from: f64,
        by: Option<f64>,
    },
    /// So many at every look during the window.
    ShowsThroughout { part: PartId, picture: Box<Picture>, differ: Range, from: f64, to: f64 },
}

/// What a display is to show. On one without colours a point is either lit or not: lit are, in the picture as on the display, those that are
/// brighter than half of the brightest, for displays can be dimmed; of a coloured point the brightest of red, green and blue counts. On one
/// with colours two points differ if red, green or blue are more than a tenth of the full scale apart, once the brightest of the display is
/// made as bright as that of the picture. A display that was never on shows no picture, not even a black one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// As the source names it.
    pub file: String,
    pub width: u32,
    pub height: u32,
    /// 3 bytes per point, red, green and blue, rows top to bottom, base64.
    pub pixels: String,
}

/// Most promises count from the beginning, and do not say so in what is written down.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn at_the_start(from: &f64) -> bool {
    *from == 0.0
}

/// What is not switched on is as warm as its room.
const ROOM_C: f64 = 25.0;

impl Expectation {
    /// The number that is measured has to lie in here.
    pub fn range(&self) -> Option<Range> {
        match self {
            Expectation::Received { .. }
            | Expectation::NotReceived { .. }
            | Expectation::Stays { .. }
            | Expectation::Fault { .. }
            | Expectation::Color { .. }
            | Expectation::ColorThroughout { .. } => None,
            Expectation::Shows { differ, .. } | Expectation::ShowsThroughout { differ, .. } => Some(*differ),
            Expectation::Volts { range, .. }
            | Expectation::Amps { range, .. }
            | Expectation::Temperature { range, .. }
            | Expectation::Busy { range, .. }
            | Expectation::Frequency { range, .. }
            | Expectation::Pulses { range, .. }
            | Expectation::Blinks { range, .. }
            | Expectation::Lit { range, .. }
            | Expectation::LitThroughout { range, .. } => Some(*range),
        }
    }

    /// Begin and end of the window, if there is one.
    pub fn window(&self) -> Option<(f64, f64)> {
        self.clone().window_mut().map(|(from, to)| (*from, *to))
    }

    pub fn window_mut(&mut self) -> Option<(&mut f64, &mut f64)> {
        match self {
            Expectation::Received { .. }
            | Expectation::Fault { .. }
            | Expectation::Lit { .. }
            | Expectation::Color { .. }
            | Expectation::Shows { .. } => None,
            Expectation::NotReceived { from, to, .. }
            | Expectation::Stays { from, to, .. }
            | Expectation::Volts { from, to, .. }
            | Expectation::Amps { from, to, .. }
            | Expectation::Temperature { from, to, .. }
            | Expectation::Busy { from, to, .. }
            | Expectation::Frequency { from, to, .. }
            | Expectation::Pulses { from, to, .. }
            | Expectation::Blinks { from, to, .. }
            | Expectation::LitThroughout { from, to, .. }
            | Expectation::ColorThroughout { from, to, .. }
            | Expectation::ShowsThroughout { from, to, .. } => Some((from, to)),
        }
    }

    /// Whether a device that does nothing keeps this promise.
    pub fn suits_the_dead(&self) -> bool {
        match self {
            Expectation::Received { .. } | Expectation::Stays { .. } | Expectation::Fault { .. } => false,
            Expectation::NotReceived { .. } => true,
            Expectation::Shows { picture, differ, .. } | Expectation::ShowsThroughout { picture, differ, .. } => {
                differ.contains(picture.lit() as f64)
            }
            Expectation::Color { range, .. } | Expectation::ColorThroughout { range, .. } => range.contains(Rgb::BLACK),
            Expectation::Temperature { range, .. } => range.contains(ROOM_C),
            other => other.range().is_none_or(|r| r.contains(0.0)),
        }
    }
}

impl Picture {
    /// Which points of a display are not as in the picture, in the order of its rows; `None` if it has another size. The runtime counts
    /// them as `nh_differ`.
    pub fn differing(&self, f: &crate::Frame) -> Option<Vec<usize>> {
        let (wanted, is) = (crate::base64::decode(&self.pixels)?, f.bytes()?);
        let most = |bytes: &[u8]| bytes.iter().max().copied().map_or(0, i32::from);
        let (full, lit) = (most(&wanted), most(&is));
        let channels = usize::from(f.channels);
        let same = |(w, is): (&[u8; 3], &[u8])| match is {
            [grey] => (2 * i32::from(*grey) > lit) == (2 * most(w) > full),
            _ => w.iter().zip(is).all(|(w, is)| (i32::from(*is) * full / lit.max(1) - i32::from(*w)).abs() * 10 <= 255),
        };
        ((self.width, self.height) == (f.width, f.height)).then(|| {
            let points = wanted.as_chunks().0.iter().zip(is.chunks(channels.max(1)));
            points.enumerate().filter(|(_, p)| !same(*p)).map(|(i, _)| i).collect()
        })
    }

    /// How many points a display without colours lights for it: so many differ on one that is dark.
    pub fn lit(&self) -> usize {
        let pixels = crate::base64::decode(&self.pixels).unwrap_or_default();
        let most = pixels.iter().max().copied().unwrap_or(0);
        pixels.as_chunks::<3>().0.iter().filter(|p| p.iter().any(|v| *v > most / 2)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_cuts_a_scenario_into_stretches() {
        let airs = |air: &[(f64, f64)]| {
            let air = air.iter().map(|&(at, speed)| Air { at, speed }).collect();
            let sc = Scenario {
                name: "x".into(),
                duration: 3.0,
                ambient_c: 25.0,
                nodes: 1,
                chain: None,
                judge: false,
                seldom: None,
                air,
                steps: Vec::new(),
                cuts: Vec::new(),
                expects: Vec::new(),
                origin: None,
            };
            sc.airs()
        };
        assert_eq!(airs(&[]), []);
        assert_eq!(airs(&[(1.0, 0.0)]), []);
        assert_eq!(airs(&[(0.0, 5.0)]), [(0.0, 3.0, 5.0)]);
        assert_eq!(airs(&[(1.0, 5.0), (2.0, 0.0)]), [(0.0, 1.0, 0.0), (1.0, 2.0, 5.0), (2.0, 3.0, 0.0)]);
        assert_eq!(airs(&[(0.0, 5.0), (1.0, 2.0), (1.0, 5.0), (3.0, 0.0)]), [(0.0, 3.0, 5.0)]);
    }

    #[test]
    fn serialises_with_stable_tags() {
        let e = Expectation::Volts { net: 3, range: Range::new(3.2, 3.4), from: 0.0, to: 1.0 };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["kind"], "volts");
        assert_eq!(serde_json::from_value::<Expectation>(v).unwrap(), e);
    }
}
