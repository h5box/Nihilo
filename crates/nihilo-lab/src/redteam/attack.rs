//! One thing that is done to a device, and what is asked of it.

use super::acts::What;
use super::device::{Contact, Feed, Serial, Surface};
use nihilo_ir::*;
use nihilo_native::Injection;
use std::fmt;

/// What the world does at one moment, to every device of a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Inject(NetId, Injection),
    Set {
        part: PartId,
        stimulus: String,
        value: f64,
        over: f64,
    },
    Param {
        part: PartId,
        element: String,
        param: String,
        value: f64,
    },
    /// The voltage of a source beyond what its knob allows.
    Source {
        part: PartId,
        element: String,
        volts: f64,
    },
    Send(PartId, Vec<u8>),
    Ambient {
        celsius: f64,
        over: f64,
    },
}

/// In which state the attack finds the device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    /// At work, so many seconds after the reference run began.
    Working(f64),
    /// So many seconds after the supply came for the first time.
    Starting(f64),
}

/// What the device owes while the attack goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum During {
    /// Every promise.
    Everything,
    /// Every promise that does not hang on what the device measures.
    Calm,
    /// Nothing, as long as it is well again afterwards.
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Attack {
    pub name: String,
    pub category: &'static str,
    pub start: Start,
    /// In the order of time, in seconds after the attack began.
    pub moves: Vec<(f64, Move)>,
    /// When everything is as it was before.
    pub length: f64,
    pub during: During,
    /// There is nothing before or after it: the device itself is another one.
    pub lasts: bool,
    /// Cheap, common and often deadly, so it comes before all others and is made for boards that are
    /// not finished, too.
    pub first: bool,
    /// Speaks for others of its kind, so all scenarios are tried afterwards.
    pub speaks: bool,
    /// Highest ambient, where it is beyond that of the design.
    pub hottest: Option<f64>,
    /// Exchanges wires of the harness or changes the cable, which only works on a design that
    /// has the parts for it.
    pub rewires: bool,
    /// The coil of a supply cable swings against the capacitors at the inlet.
    pub swings: bool,
    /// Name of the scenario that shows best what this attack does, if it is not the
    /// usual one.
    pub measure: Option<String>,
    /// Other scenarios that this piece has to stand from beginning to end as well, because they look at how it differs.
    pub also: Vec<String>,
    /// No promise of any scenario that was tried finds a difference: whatever happens, nobody has looked at it.
    pub unwatched: bool,
    /// Something that people do with a device as well, or that just happens to it. It may do
    /// something else then, and nothing is wrong.
    pub uses: Option<What>,
    /// Why there is no such attack although there should be.
    pub impossible: Option<String>,
    pub cause: Cause,
}

/// What a designer has to know to do something about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Cause {
    /// A spark into this contact.
    Spark {
        contact: String,
        net: NetId,
        volts: f64,
    },
    /// This contact touches something of this voltage.
    Wire {
        contact: String,
        net: NetId,
        volts: f64,
        powered: bool,
    },
    /// Two wires of a cable have changed places.
    Exchange {
        contacts: String,
    },
    /// The supply does something.
    Supply {
        feed: String,
    },
    Bus {
        net: NetId,
    },
    Serial {
        terminal: String,
    },
    Heat {
        celsius: f64,
    },
    Finger {
        button: String,
    },
    /// One thing after another.
    Twice {
        what: String,
        /// One of them takes the supply away.
        supply: bool,
    },
    Pieces,
    /// Of the firmware.
    Clock,
    Knob {
        name: String,
        part: PartId,
    },
}

/// What a designer would have to change for a finding to go away.
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Cause::Spark { contact, .. } | Cause::Wire { contact, .. } => write!(f, "{contact}"),
            Cause::Exchange { contacts } => write!(f, "{contacts}"),
            Cause::Supply { feed } => write!(f, "{feed}"),
            Cause::Bus { .. } => write!(f, "bus"),
            Cause::Serial { terminal } => write!(f, "{terminal}"),
            Cause::Heat { .. } => write!(f, "temperature"),
            Cause::Finger { button } => write!(f, "{button}"),
            Cause::Twice { what, .. } => write!(f, "{what}"),
            Cause::Pieces => write!(f, "tolerances"),
            Cause::Clock => write!(f, "clock"),
            Cause::Knob { name, .. } => write!(f, "{name}"),
        }
    }
}

impl Attack {
    /// One that finds the device at work and leaves everything as it was.
    pub fn new(category: &'static str, what: impl AsRef<str>, cause: Cause) -> Attack {
        Attack {
            name: format!("{category} {}", what.as_ref()),
            category,
            start: Start::Working(0.0),
            moves: Vec::new(),
            length: 0.0,
            during: During::Nothing,
            lasts: false,
            first: false,
            speaks: false,
            hottest: None,
            rewires: false,
            swings: false,
            measure: None,
            also: Vec::new(),
            unwatched: false,
            uses: None,
            impossible: None,
            cause,
        }
    }

    pub fn first(mut self, first: bool) -> Attack {
        self.first = first;
        self
    }

    pub fn from(mut self, start: Start) -> Attack {
        self.start = start;
        self
    }

    pub fn owes(mut self, during: During) -> Attack {
        self.during = during;
        self
    }

    pub fn uses(mut self, what: What) -> Attack {
        self.uses = Some(what);
        self
    }

    /// Whether it is among those to begin with, and no other scenario than the usual one has a say in it.
    pub fn stands_alone(&self) -> bool {
        self.first && !self.speaks && !self.rewires && self.measure.is_none()
    }

    pub fn speaks(mut self, speaks: bool) -> Attack {
        self.speaks = speaks;
        self
    }

    /// One more move. The attack lasts at least until then.
    pub fn at(mut self, seconds: f64, what: Move) -> Attack {
        self.length = self.length.max(seconds);
        self.moves.push((seconds, what));
        self
    }

    /// Another voltage at this source.
    pub fn volts(self, seconds: f64, f: &Feed, volts: f64) -> Attack {
        f.volts(seconds, volts, 0.0).into_iter().fold(self, |a, (at, m)| a.at(at, m))
    }

    pub fn all_at(self, seconds: f64, moves: impl IntoIterator<Item = Move>) -> Attack {
        moves.into_iter().fold(self, |a, m| a.at(seconds, m))
    }

    /// Something outside holds a net for a while.
    pub fn hold(self, from: f64, seconds: f64, net: NetId, volts: f64, ohms: f64) -> Attack {
        self.at(from, Move::Inject(net, Injection::Source { volts, ohms })).at(from + seconds, Move::Inject(net, Injection::None))
    }

    /// The part whose knob it turns.
    pub fn turns(&self) -> Option<PartId> {
        if let Cause::Knob { part, .. } = self.cause { Some(part) } else { None }
    }

    pub fn tolerated(&self) -> Verdict {
        if self.during == During::Nothing { Verdict::Recovered } else { Verdict::Unharmed }
    }

    /// Whether the device has to keep its promises while its supply is another one.
    pub fn is_other_supply(&self) -> bool {
        self.during == During::Everything && matches!(self.cause, Cause::Supply { .. } | Cause::Pieces)
    }

    pub fn is_spark(&self) -> bool {
        matches!(self.cause, Cause::Spark { .. })
    }

    /// Whether nothing but the attack happens until it is over. What a scenario does with the device
    /// meanwhile would take it out of the state in which the second blow has to find it.
    pub fn is_alone(&self) -> bool {
        matches!(self.cause, Cause::Twice { .. })
    }

    /// Whether this is a state in which a device is used and no event: what the scenario
    /// shows of a second goes on for hours.
    pub fn is_state(&self) -> bool {
        self.during != During::Nothing || matches!(self.cause, Cause::Heat { .. })
    }

    /// Whether the supply leaves the range in which the device has to work.
    pub fn moves_supply(&self) -> bool {
        self.during == During::Nothing
            && matches!(self.cause, Cause::Supply { .. } | Cause::Wire { powered: false, .. } | Cause::Twice { supply: true, .. })
    }
}

impl Feed {
    /// The source itself at another voltage. There is no such move for one with its voltage inside.
    pub fn turned(&self, volts: f64, over: f64) -> Move {
        match &self.knob {
            Some(k) => Move::Set { part: self.part, stimulus: k.clone(), value: volts, over },
            None => Move::Param { part: self.part, element: self.element.clone(), param: "volts".into(), value: volts },
        }
    }

    /// Another voltage at the source from `at` on, reached in a straight line where it has a knob.
    pub fn volts(&self, at: f64, volts: f64, over: f64) -> Vec<(f64, Move)> {
        /// Between the voltages being the same and the plug going in, and until the other supply goes.
        const EXCHANGE: f64 = 1e-3;
        let stand_in = || (at, Move::Inject(self.net, Injection::Source { volts, ohms: self.ohms }));
        match volts == self.volts {
            _ if !self.inside => vec![(at, self.turned(volts, over))],
            // It is its own supply that the device starts with.
            true if at == 0.0 => Vec::new(),
            true => {
                vec![stand_in(), (at + EXCHANGE, self.plug()), (at + 2.0 * EXCHANGE, Move::Inject(self.net, Injection::None))]
            }
            false => vec![stand_in(), (at, self.pull())],
        }
    }

    /// A longer or thinner cable.
    pub fn cable(&self, ohms: f64) -> Move {
        self.plug.ohms(ohms)
    }

    pub fn pull(&self) -> Move {
        self.plug.close(false)
    }

    pub fn plug(&self) -> Move {
        self.plug.close(true)
    }

    /// A person takes the plug out, or puts it back in. A source that looks for a
    /// device before it switches on starts anew.
    pub fn unplug(&self, d: &Design, out: bool) -> Move {
        match d.def(self.part).stimuli.iter().find(|s| s.name == CONNECTED) {
            Some(s) => Move::Set { part: self.part, stimulus: s.name.clone(), value: f64::from(!out), over: 0.0 },
            None if out => self.pull(),
            None => self.plug(),
        }
    }
}

impl Serial {
    /// Takes the cable out or puts it back in, if the part knows what that is.
    pub fn unplug(&self, d: &Design, out: bool) -> Option<Move> {
        let can = d.def(self.part).stimuli.iter().any(|s| s.name == CONNECTED);
        can.then(|| Move::Set { part: self.part, stimulus: CONNECTED.into(), value: f64::from(!out), over: 0.0 })
    }
}

impl Surface {
    /// Takes out every cable that could feed the device, or puts them all back in.
    pub fn unplug(&self, d: &Design, out: bool) -> Vec<Move> {
        let feeds = self.feeds.iter().map(|f| if out { f.pull() } else { f.plug() });
        feeds.chain(self.serials.iter().filter_map(|s| s.unplug(d, out))).collect()
    }
}

/// Stimulus by which parts of the harness are unplugged.
pub const CONNECTED: &str = "connected";
/// The stimulus of a cell that can be put in the wrong way round.
pub const TURNED: &str = "turned";

impl Contact {
    pub fn wire(&self, volts: f64, powered: bool) -> Cause {
        Cause::Wire { contact: self.name.clone(), net: self.net, volts, powered }
    }
}

/// `12ms`, `4.7us`: short enough for a name, and exact enough to find the moment.
pub fn time(seconds: f64) -> String {
    format_si(format!("{seconds:.3e}").parse().unwrap_or(seconds), Unit::Second)
}

pub fn volts(volts: f64) -> String {
    format_si(format!("{volts:.2e}").parse().unwrap_or(volts), Unit::Volt)
}
