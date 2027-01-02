//! Part definitions: everything Nihilo knows about one orderable component,
//! across all physical domains (electrical, mechanical, thermal, commercial,
//! behavioural).

use crate::{Face, Quantity, Range, Span};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type DefId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartClass {
    Resistor,
    Capacitor,
    Inductor,
    Fuse,
    Diode,
    Led,
    Transistor,
    Regulator,
    Mcu,
    Sensor,
    Display,
    Logic,
    Connector,
    Switch,
    Sounder,
    TestPoint,
    Motor,
    /// A motor with its gear and its controller in one case, moved by commands.
    Servo,
    Battery,
    Gear,
    Bearing,
    Cable,
    Relay,
    /// Crystals and resonators, which need capacitors around them.
    Crystal,
    /// A board of somebody else's that is soldered to this one.
    Module,
    /// Exists only in the simulated outside world: a USB host, a serial
    /// terminal. Never bought, never placed.
    Harness,
    Other,
}

impl PartClass {
    /// Whether the range of temperatures of such a part is that of its own body, with the heat that it makes itself:
    /// Murata and Kyocera say so of ceramic capacitors, Coilcraft, Eaton and Panasonic of coils, JST of the contacts of
    /// connectors, and a resistor may turn no power into heat at the end of its range. The range of any other part is that
    /// of the air around it.
    pub fn range_is_of_the_body(self) -> bool {
        matches!(self, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Connector)
    }

    /// Reference-designator prefix.
    pub fn prefix(self) -> &'static str {
        match self {
            PartClass::Resistor => "R",
            PartClass::Capacitor => "C",
            PartClass::Inductor => "L",
            PartClass::Fuse => "F",
            PartClass::Diode | PartClass::Led => "D",
            PartClass::Transistor => "Q",
            PartClass::Regulator
            | PartClass::Mcu
            | PartClass::Sensor
            | PartClass::Display
            | PartClass::Logic
            | PartClass::Module
            | PartClass::Other => "U",
            PartClass::Connector => "J",
            PartClass::Switch => "SW",
            PartClass::Sounder => "BZ",
            PartClass::TestPoint => "TP",
            PartClass::Motor | PartClass::Servo => "M",
            PartClass::Battery => "BT",
            PartClass::Gear | PartClass::Bearing => "MP",
            PartClass::Cable => "W",
            PartClass::Relay => "K",
            PartClass::Crystal => "Y",
            PartClass::Harness => "X",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartDef {
    /// Type name in source, e.g. `Sht40`.
    pub name: String,
    /// Package that defines it, e.g. `sensor/sht40`.
    pub package: String,
    pub version: String,
    pub brief: String,
    pub class: PartClass,
    pub pins: Vec<PinDef>,
    pub ports: Vec<PortDef>,
    /// Alternate-function table of a microcontroller.
    pub functions: Vec<FunctionDef>,
    /// Land patterns by name. The first is the default; a catalog row may pick
    /// another.
    pub footprints: Vec<Footprint>,
    pub body: Body,
    pub ratings: Ratings,
    pub needs: Vec<Need>,
    pub stimuli: Vec<StimulusDef>,
    /// What the source may set, in order. `Part::params` also has columns of the catalog.
    pub params: Vec<String>,
    pub behavior: Option<Behavior>,
    /// For a two-terminal part used inside a `--` chain: indices of the pin on
    /// the left and on the right.
    pub through: Option<(usize, usize)>,
    /// Firmware driver files (paths inside the package).
    pub drivers: Vec<String>,
    /// What has to be bought with every piece: the pin header of a module that
    /// comes without one.
    pub accessories: Vec<Accessory>,
    /// Of a connector: what is bought for the end of a cable that goes into it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mates: Vec<Mate>,
    /// Delivered with the device and wired to it, but not soldered to the board: a motor, a
    /// battery, a cable.
    #[serde(default)]
    pub off_board: bool,
    /// The housing on its leads, or the one that goes into it, as its maker numbers that: `PHR-2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plug: Option<String>,
    /// Of a part with a plug at its leads: the pin at each contact of the socket, from contact 1 on; `None` for an empty one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plug_pins: Vec<Option<usize>>,
    /// Why nobody can count on that order: those who sell the part do not agree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plug_varies: Option<String>,
    /// Pins that a contact inside leads on, or that an amplifier or a sensor inside listens to, also if the circuit has those only for who asks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub analog: Vec<usize>,
    /// What one piece weighs.
    #[serde(default)]
    pub mass_g: Option<f64>,
    /// Which of its settings are gone when its supply was, and how that is known, for whoever writes its firmware.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forgets: Option<String>,
    /// What its model leaves out, and which of its numbers no document has: a sentence each, for whoever uses it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumes: Vec<String>,
    /// How it breaks, where the package says more than its elements do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fails: Vec<crate::WayToFail>,
    /// Its model says how warm it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tells_temperature: bool,
    /// Of a camera: what it sees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// Of a display: its pixels, across and up, as one reads it and as its model gives the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<(u32, u32)>,
    #[serde(default)]
    pub span: Option<Span>,
}

impl PartDef {
    /// Whether a pin is a shaft: turned, not wired.
    pub fn turns(&self, pin: usize) -> bool {
        self.ports.iter().any(|p| p.interface == Interface::Shaft && p.roles.iter().any(|(_, i)| *i == pin))
    }

    /// Whether the part looks at the level of this pin. An open drain without input levels that no port reads, such as a flag,
    /// only pulls down.
    pub fn listens(&self, pin: usize) -> bool {
        let p = &self.pins[pin];
        let read = self.ports.iter().any(|x| x.roles.iter().any(|(_, i)| *i == pin));
        p.kind.has_input() && (p.kind != PinKind::OpenDrain || p.vih.is_some() || p.vil.is_some() || read)
    }

    pub fn pin(&self, name: &str) -> Option<usize> {
        self.pins.iter().position(|p| p.name == name)
    }
    /// Whether an `ldo` that aims at so many volts at this pin only passes its input on, as an
    /// electronic fuse does: the output can never have that much.
    pub fn passes_on(&self, output: usize, volts: f64) -> bool {
        self.pins[output].operating.is_some_and(|range| volts > range.max)
    }
    pub fn is_virtual(&self) -> bool {
        self.class == PartClass::Harness
    }
    /// Bare holes with copper around them, into which somebody solders wires.
    pub fn takes_wires(&self) -> bool {
        let drilled = |p: &PinDef| self.hole_mm(p).is_some();
        self.class == PartClass::TestPoint && !self.pins.is_empty() && self.pins.iter().all(drilled)
    }
    /// How wide the hole at this pin is, of several or of a slot the most that a round wire has.
    pub fn hole_mm(&self, pin: &PinDef) -> Option<f64> {
        let pads = self.footprints.iter().flat_map(|f| &f.pads).filter(|p| pin.pads.contains(&p.num));
        pads.filter_map(|p| p.drill).map(|(a, b)| a.min(b)).max_by(f64::total_cmp)
    }
    /// It has a footprint and a place in the layout.
    pub fn on_board(&self) -> bool {
        !self.is_virtual() && !self.off_board
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinKind {
    PowerIn,
    PowerOut,
    Ground,
    /// Digital input.
    Input,
    /// Push-pull digital output.
    Output,
    /// Digital, direction set at run time.
    Bidir,
    /// Pulls low or lets go; may also be read.
    OpenDrain,
    Analog,
    /// Has no direction of its own: resistor ends, connector contacts.
    Passive,
    /// Must stay unconnected.
    NoConnect,
}

impl PinKind {
    pub fn is_digital(self) -> bool {
        matches!(self, PinKind::Input | PinKind::Output | PinKind::Bidir | PinKind::OpenDrain)
    }
    /// Tells high from low.
    pub fn has_input(self) -> bool {
        self.is_digital() && self != PinKind::Output
    }
}

/// `ratio * supply + offset`, in volts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Threshold {
    pub ratio: f64,
    pub offset: f64,
}

impl Threshold {
    pub fn at(&self, supply: f64) -> f64 {
        self.ratio * supply + self.offset
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinDef {
    pub name: String,
    /// Footprint pads that carry this pin (USB-C has four VBUS contacts).
    pub pads: Vec<String>,
    pub kind: PinKind,
    /// Name of the pin that powers this pin's I/O cell.
    pub supply: Option<String>,
    /// Name of the ground pin that everything about this pin counts from, where that is not the first ground of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    /// Recommended voltage at the pin. For `PowerOut` it is the output voltage.
    pub operating: Option<Range>,
    /// The parameter that `operating` is multiplied by: the cells in series of a battery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per: Option<String>,
    /// Absolute maximum, relative to ground.
    pub absolute: Option<Range>,
    /// Absolute maximum above the pin's own supply (`VDD + 0.3 V` style);
    /// applies in addition to `absolute`.
    pub absolute_over_supply: Option<f64>,
    pub vih: Option<Threshold>,
    pub vil: Option<Threshold>,
    /// Output resistance when driving, ohms.
    pub drive_ohms: Option<f64>,
    /// Internal pull resistor when enabled, ohms.
    pub pull_ohms: Option<f64>,
    pub max_amps: Option<f64>,
    pub leakage_amps: Option<f64>,
    /// What the pin's protection may carry for good; 5 mA where nothing is said.
    pub clamp_max_amps: Option<f64>,
    pub farads: Option<f64>,
    /// Of a supply pin: the most that the part takes there while it works, amperes. `max_amps` is
    /// what the pin survives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draws_amps: Option<f64>,
    /// The smallest difference that the part tells here, V: a count of a converter or its noise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<f64>,
    /// The level at which the part keeps still, high or low: the enable of a driver. Nothing in the part holds it there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rests_high: Option<bool>,
    /// Of an output: the pin that makes it let go, and whether by a high level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_while: Option<(String, bool)>,
    /// Must be connected for the part to work even though nothing drives it.
    pub required: bool,
    /// Its maker allows that nothing is wired to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// Of a connector: ends inside its housing, behind a transformer or at a lamp, where no plug reaches it.
    pub inside: bool,
    /// Here a charger looks for the thermistor of its cell. In words, what it does without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermistor: Option<String>,
}

/// A named bundle of pins that speaks a known interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub name: String,
    pub interface: Interface,
    /// Role to pin index, e.g. `sda` -> 0.
    pub roles: Vec<(String, usize)>,
    /// 7-bit address of an I2C target.
    pub address: Option<u8>,
    /// Others at which it answers as well from the moment it gets power, such as one for all of its kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<u8>,
    pub max_hertz: Option<f64>,
    /// Pull-ups the part already carries, ohms.
    pub pullup_ohms: Option<f64>,
}

/// What the two sides of a connection agree on. Roles are named as the chip that leads
/// the conversation sees them: `tx` of a port goes to `tx` of the chip, whatever the pin
/// of the part is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interface {
    I2c,
    Uart,
    Spi,
    /// One wire on which both sides send, in turns: the bus of servos.
    Half,
    /// Between a chip and its CAN transceiver.
    Can,
    /// The pair between CAN transceivers.
    Canbus,
    /// The pair between RS-485 transceivers.
    Rs485,
    /// Digital input of a microcontroller.
    Input,
    /// Push-pull output of a microcontroller.
    Output,
    Pwm,
    /// Six switches of three half bridges: `uh` is the upper one of phase u.
    Bridge,
    /// The three wires of a motor.
    Phases,
    /// Two square waves a quarter apart, and one pulse per turn.
    Encoder,
    Adc,
    Dac,
    /// Digital sound.
    I2s,
    /// One edge per step, and a level for the direction.
    Step,
    /// Single-wire programming and debug port.
    Swio,
    /// The same for Arm cores.
    Swd,
    /// A USB cable: supply, configuration channels, data pair.
    Usb,
    /// The data pair of a chip that speaks USB at full speed.
    Usbfs,
    /// Things that turn together. Not a wire, but joined like one.
    Shaft,
}

/// What the leading side of an interface does with one of its wires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Pushes high and low.
    Drives,
    /// Pulls low or lets go, and listens.
    Sinks,
    Reads,
    /// Drives or listens, by turns.
    Both,
    /// Not a level but a voltage, a current or an angle.
    Analog,
}

/// One signal of an [`Interface`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleDef {
    pub name: &'static str,
    pub flow: Flow,
    /// Without it a connection makes no sense. A sensor may leave the data pair of a USB
    /// cable open, but not half of an I2C bus.
    pub needed: bool,
}

const fn must(name: &'static str, flow: Flow) -> RoleDef {
    RoleDef { name, flow, needed: true }
}
const fn may(name: &'static str, flow: Flow) -> RoleDef {
    RoleDef { name, flow, needed: false }
}

impl Interface {
    pub const ALL: [Interface; 22] = [
        Interface::I2c,
        Interface::Uart,
        Interface::Spi,
        Interface::Half,
        Interface::Can,
        Interface::Canbus,
        Interface::Rs485,
        Interface::Input,
        Interface::Output,
        Interface::Pwm,
        Interface::Bridge,
        Interface::Phases,
        Interface::Encoder,
        Interface::Adc,
        Interface::Dac,
        Interface::I2s,
        Interface::Step,
        Interface::Swio,
        Interface::Swd,
        Interface::Usb,
        Interface::Usbfs,
        Interface::Shaft,
    ];

    /// Name used in source: `mcu.pwm(buzz)`, `port i2c I2C { .. }`.
    pub fn parse(s: &str) -> Option<Self> {
        Interface::ALL.into_iter().find(|i| i.name().eq_ignore_ascii_case(s))
    }
    pub fn name(self) -> &'static str {
        match self {
            Interface::I2c => "i2c",
            Interface::Uart => "uart",
            Interface::Spi => "spi",
            Interface::Half => "half",
            Interface::Can => "can",
            Interface::Canbus => "canbus",
            Interface::Rs485 => "rs485",
            Interface::Input => "in",
            Interface::Output => "out",
            Interface::Pwm => "pwm",
            Interface::Bridge => "bridge",
            Interface::Phases => "phases",
            Interface::Encoder => "encoder",
            Interface::Adc => "adc",
            Interface::Dac => "dac",
            Interface::I2s => "i2s",
            Interface::Step => "step",
            Interface::Swio => "swio",
            Interface::Swd => "swd",
            Interface::Usb => "usb",
            Interface::Usbfs => "usbfs",
            Interface::Shaft => "shaft",
        }
    }
    /// Every signal that it has, in the order in which they are written.
    pub fn roles(self) -> &'static [RoleDef] {
        use Flow::*;
        match self {
            Interface::I2c => const { &[must("sda", Sinks), must("scl", Sinks)] },
            // Swapped names are found when nothing is in common; one direction alone is a use.
            Interface::Uart => const { &[may("tx", Drives), may("rx", Reads), may("cts", Reads), may("rts", Drives)] },
            // A display needs no `miso`, a converter no `mosi`.
            Interface::Spi => const { &[must("sck", Drives), may("mosi", Drives), may("miso", Reads), may("cs", Drives)] },
            Interface::Half => const { &[must("data", Both)] },
            Interface::Can => const { &[must("tx", Drives), must("rx", Reads)] },
            Interface::Canbus => const { &[must("h", Analog), must("l", Analog)] },
            Interface::Rs485 => const { &[must("a", Analog), must("b", Analog)] },
            Interface::Input => const { &[must("pin", Reads)] },
            Interface::Output => const { &[must("pin", Drives)] },
            Interface::Pwm => const { &[must("out", Drives)] },
            // A driver with one input per phase has the upper ones only.
            Interface::Bridge => {
                const { &[must("uh", Drives), may("ul", Drives), may("vh", Drives), may("vl", Drives), may("wh", Drives), may("wl", Drives)] }
            }
            Interface::Phases => const { &[must("u", Analog), must("v", Analog), must("w", Analog)] },
            Interface::Encoder => const { &[must("a", Reads), must("b", Reads), may("z", Reads)] },
            Interface::Adc => const { &[must("in", Analog)] },
            Interface::Dac => const { &[must("out", Analog)] },
            // Named after what the controller does; an amplifier has no `record`, a microphone no `play`.
            Interface::I2s => const { &[must("bck", Drives), must("ws", Drives), may("play", Drives), may("record", Reads)] },
            Interface::Step => const { &[must("step", Drives), may("dir", Drives)] },
            Interface::Swio => const { &[must("swio", Both)] },
            Interface::Swd => const { &[must("swdio", Both), must("swclk", Reads)] },
            Interface::Usb => {
                const { &[must("vbus", Analog), must("gnd", Analog), may("cc1", Analog), may("cc2", Analog), may("dp", Both), may("dm", Both)] }
            }
            Interface::Usbfs => const { &[must("dp", Both), must("dm", Both)] },
            Interface::Shaft => const { &[must("shaft", Analog)] },
        }
    }
    pub fn role(self, name: &str) -> Option<&'static RoleDef> {
        self.roles().iter().find(|r| r.name == name)
    }
    pub fn flow(self, role: &str) -> Option<Flow> {
        self.role(role).map(|r| r.flow)
    }
    /// Several parts may hang on the same wires of one controller.
    pub fn is_shared(self) -> bool {
        matches!(self, Interface::I2c | Interface::Spi | Interface::I2s | Interface::Half)
    }
    /// Bits go over it one after another.
    pub fn is_serial(self) -> bool {
        use Interface::*;
        matches!(self, I2c | Uart | Spi | Half | Can | Canbus | Rs485 | I2s | Swio | Swd | Usbfs)
    }
    /// It joins parts with each other, and no pin of a controller can be it.
    pub fn is_between_parts(self) -> bool {
        use Interface::*;
        matches!(self, Canbus | Rs485 | Phases | Usb | Shaft)
    }
}

/// One peripheral function of a microcontroller and every way to route it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionDef {
    pub interface: Interface,
    pub roles: Vec<String>,
    pub maps: Vec<FunctionMap>,
    /// The pin whose voltage a converter compares its inputs with. `None` where the chip has a reference of its own, or
    /// where nobody has said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionMap {
    /// For each role, parallel to [`FunctionDef::roles`], the pins it can have: indices,
    /// the one to prefer first. The choice for one role does not bind another.
    pub pins: Vec<Vec<usize>>,
    /// Peripheral instance, e.g. `TIM1`. Two functions may share a peripheral
    /// only when their `channel` differs.
    pub peripheral: String,
    pub channel: Option<u32>,
    /// Pin-remap fields that must hold these values. Two functions are
    /// compatible only if they agree on every field both mention.
    pub remap: BTreeMap<String, u32>,
    /// What firmware has to know besides: `complementary` is 1 for the inverted
    /// output of a timer channel.
    pub attrs: BTreeMap<String, i64>,
}

impl FunctionMap {
    /// `PA9|PB6/PA10`: the pins of each role, `between` one role and the next.
    pub fn show_pins(&self, def: &PartDef, between: &str) -> String {
        let role = |pins: &Vec<usize>| pins.iter().map(|&p| def.pins[p].name.as_str()).collect::<Vec<_>>().join("|");
        self.pins.iter().map(role).collect::<Vec<_>>().join(between)
    }
}

/// Something the part's datasheet requires around it. Inference satisfies
/// these; `check` verifies that they exist, `drc` where they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Need {
    /// Capacitor from `pin` to ground, measured like [`PlacementHint::Near`].
    ///
    /// [`PlacementHint::Near`]: crate::PlacementHint::Near
    Decoupling {
        pin: usize,
        /// The other end, if it is not ground: charge pumps and bootstrap supplies.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<usize>,
        farads: f64,
        within_mm: f64,
        /// All capacitors between the two ends together may not have more.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<f64>,
        /// Series resistance with which the part is stable, ohms.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        esr: Option<Range>,
        /// What stands across it, where the voltages of its nets do not tell: volts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        volts: Option<f64>,
    },
    /// Resistor from `pin` to its supply.
    PullUp {
        pin: usize,
        ohms: f64,
    },
    PullDown {
        pin: usize,
        ohms: f64,
    },
    /// A crystal swings at its frequency with this capacitance between its ends, farads.
    Load {
        pins: (usize, usize),
        farads: f64,
    },
    /// The part runs from a crystal between these pins as soon as its parameter, an index into
    /// [`PartDef::params`], says at which frequency. At 0 Hz the pins are like any other.
    Crystal {
        pins: (usize, usize),
        param: usize,
    },
    /// The first pin never lies more than `reverse` volts below the second: electrolytics, cells.
    Polarity {
        pins: (usize, usize),
        reverse: f64,
    },
    /// The maker says on which net this pin has to lie: that of the other one, straight or
    /// through a resistor.
    Tie {
        pin: usize,
        to: usize,
    },
    /// The line from this pin to the plug has so many ohms in it, resistors and all, or `None`: nothing may stand there but a guard
    /// against sparks and a choke for both wires of a pair.
    Series {
        pin: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ohms: Option<Range>,
    },
    /// While nobody sends, the first pin has to lie so many volts above the second: a receiver that
    /// knows no rest between its thresholds.
    Idle {
        pins: (usize, usize),
        volts: f64,
    },
    /// What goes from the first pin to the second is limited to so many volts over the resistor at `by`; the
    /// range is what one piece differs from another.
    Limit {
        pins: (usize, usize),
        by: usize,
        volts: Range,
    },
    /// A converter that switches one half itself needs a diode outside that carries the current of the coil in the
    /// other: from the first pin to the second, or to its output if there is no second. It has to block what stands
    /// at `under`, or what the converter makes.
    Diode {
        anode: usize,
        cathode: Option<usize>,
        under: Option<usize>,
    },
    /// A regulator whose own current leaves through its output: with less than this drawn there, the voltage climbs.
    LeastLoad {
        pin: usize,
        amps: f64,
    },
    /// An amplifier whose output bears no more capacitance than this as a follower, and in proportion more with gain, which the
    /// resistors at `by`, its inverting input, set.
    MostLoad {
        pin: usize,
        farads: f64,
        by: usize,
    },
    /// The factory must be able to touch this pin: programming, test.
    Access {
        pin: usize,
    },
    /// The magnet that turns above it.
    Magnet(crate::Felt),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ratings {
    /// Maximum dissipation at 25 °C ambient, watts.
    pub watts: Option<f64>,
    /// Maximum voltage across a two-terminal part.
    pub volts: Option<f64>,
    /// Maximum continuous current through the part.
    pub amps: Option<f64>,
    /// Peak (pulsed) current.
    pub peak_amps: Option<f64>,
    /// `peak_amps` is that of half a sine wave so long, as rectifiers are tested, and a shorter pulse may be
    /// higher. Without this no moment may have more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surge_seconds: Option<f64>,
    /// Junction-to-ambient thermal resistance on a typical board, °C/W.
    pub theta_ja: Option<f64>,
    /// Junction to the copper below the pads, °C/W: theta-JB of a datasheet, or theta-JC of the side
    /// with a die pad that is soldered down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theta_jb: Option<f64>,
    pub junction_c: Option<Range>,
    pub ambient_c: Option<Range>,
    /// Of a cell: where it may be charged, °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_ambient_c: Option<Range>,
    /// Human-body-model ESD rating, volts.
    pub esd_hbm_volts: Option<f64>,
    /// Contact discharge after IEC 61000-4-2, for parts made to take it.
    pub esd_contact_volts: Option<f64>,
    /// The same of the pins for wires that lead outside, those that may go far below ground: they bear it themselves, and
    /// protect nothing beside them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esd_bus_volts: Option<f64>,
    /// Of a connector: the wires that its contacts hold, or those of the plug that belongs to it, m2 of copper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wires_m2: Option<Range>,
    /// The thickest of two equal wires that one of its contacts holds together, m2 of copper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin_m2: Option<f64>,
    /// The highest voltage at which a surge clamp does nothing. What it clamps goes far above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standoff_volts: Option<f64>,
    /// What a typical diode lets through backwards at some 5 V, amperes: at 25 °C and at 100 °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaks_amps: Option<Range>,
    /// How far the gate of a field-effect transistor may stand from its source, either way; how far the base of a
    /// bipolar one from its emitter, which only the way backwards can reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_volts: Option<f64>,
    /// The resistance of a field-effect transistor that is on, at 125 °C over that at 25 °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hot: Option<f64>,
}

/// A knob the outside world turns while the device runs: a finger on a button,
/// the room temperature, the voltage of a power supply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StimulusDef {
    pub name: String,
    pub default: Quantity,
    pub range: Option<Range>,
    /// What it may be where finished boards are tested, if the package says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bench: Option<Range>,
    /// Somebody at the harness does it now and then, and undoes it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passing: bool,
    /// Every piece has some value of the range, for good, and the design may meet any of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub differs: bool,
    /// What an instrument of the bench is told to do. It says nothing about the world but what
    /// scenarios make of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub instrument: bool,
    /// Neither a hand nor the weather does it to a finished device: only tests set it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aside: bool,
    pub brief: String,
    /// It is the same for every board on the bench, and a person can tell what it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Ask>,
    /// A person at a test bench can bring it about, and so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<Hand>,
}

/// What a person at a test bench is told to do. `{}` stands for the value, with its unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hand {
    /// "Hold the magnet {} away from the sensor."
    pub does: String,
    /// The same in Chinese.
    pub does_zh: String,
}

/// What a person at a test bench is asked to measure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// "temperature of the air beside the jig"
    pub what: String,
    /// The same in Chinese.
    pub what_zh: String,
    /// The answer may be so far from what the part gets, in the unit of the stimulus.
    pub within: f64,
}

/// Behavioural model written in C against `nh_model.h`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Behavior {
    pub kind: BehaviorKind,
    /// C file inside the package.
    pub file: String,
    /// The `const nh_model` symbol the file defines.
    pub symbol: String,
    /// The model shows text to the outside world, as a terminal does.
    pub shows_text: bool,
    /// It can be sent text.
    pub takes_text: bool,
    /// It does nothing with a text before the end of the line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lines: bool,
    /// Supply pin that powers the model.
    pub supply: Option<usize>,
    /// Model starts above `on` volts and stops below `off` volts.
    pub supply_on: f64,
    pub supply_off: f64,
    /// `element.parameter` of the circuit in the part that the model sets while it runs. What the package says of them is where they begin.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub tunes: std::collections::BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BehaviorKind {
    Device,
    Mcu(Box<McuInfo>),
}

/// A cache of the flash that replaces the line used least recently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryCache {
    pub bytes: u32,
    /// Bytes of a line.
    pub line: u32,
    /// In how many places a line can stand.
    pub ways: u32,
    /// What came first has to go first, not what was used least recently.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub oldest: bool,
}

/// What the instructions of a RISC-V core take, in cycles without waiting for memory. Those that are
/// not named here take one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreCycles {
    pub load: u8,
    /// On top of it if the next instruction needs what was read.
    pub load_use: u8,
    pub store: u8,
    /// The same where neither flash nor RAM is, but the registers of a unit of the chip.
    pub unit_load: u8,
    pub unit_store: u8,
    pub jump: u8,
    /// One that is taken.
    pub branch: u8,
    /// The upper half of a product.
    pub multiply_high: u8,
    pub divide: u8,
    /// On top of it for every zero in front of the highest one of the divisor, which is taken without its sign.
    pub divisor_zeros: u8,
    /// On top of a load or a store that reaches into a second word. 0 if one at an address that is no
    /// multiple of its bytes raises an exception.
    pub unaligned: u8,
    /// On top of a jump that is taken to an instruction of 4 bytes that begins in the middle of a word.
    pub across: u8,
    /// On top of the instruction right in front of a jump through the register that it writes.
    #[serde(default)]
    pub jump_use: u8,
    pub fence: u8,
    /// A register of the core that the standard knows; `mscratch` and those of the maker take one.
    pub csr: u8,
}

impl CoreCycles {
    /// With more, a core would get too far ahead of the rest of its chip.
    pub const MOST: u8 = 40;
}

impl Default for CoreCycles {
    /// Taken for granted where nobody says anything; `rt/nh_cpu.h` compares them with a chip.
    fn default() -> Self {
        CoreCycles {
            load: 2,
            load_use: 0,
            store: 2,
            unit_load: 2,
            unit_store: 2,
            jump: 3,
            branch: 3,
            multiply_high: 1,
            divide: 1,
            divisor_zeros: 0,
            unaligned: 0,
            across: 0,
            jump_use: 0,
            fence: 1,
            csr: 1,
        }
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Addresses of units of a chip at which a load and a store take so many cycles, all of them. The first that has an
/// address counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitBus {
    pub base: u32,
    pub bytes: u32,
    pub load: u8,
    pub store: u8,
}

/// A part of flash or RAM that a processor sees a second time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryWindow {
    pub base: u32,
    pub bytes: u32,
    /// The address in `flash` or `ram` of its first byte.
    pub of: u32,
    /// Data is read here without a look into the cache.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_lookup: bool,
    /// Data that is read here is not kept in the cache.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_allocate: bool,
}

/// A memory of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRange {
    pub base: u32,
    pub bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McuInfo {
    /// Instruction set, e.g. `rv32ec`.
    pub isa: String,
    pub flash_base: u32,
    pub flash_bytes: u32,
    pub ram_base: u32,
    pub ram_bytes: u32,
    /// A second RAM, which holds data and no code. The model of the chip keeps its bytes behind those of `ram`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_ram: Option<MemoryRange>,
    /// Other addresses at which the same bytes are seen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<MemoryWindow>,
    /// So many bytes of the flash behind the program can be changed by the program itself.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rewritable: u32,
    /// The program says for each so many bytes of the addresses of the flash which of its bytes are seen there. 0 if
    /// nobody can move them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mapped: u32,
    /// Between the flash and the core, for instructions, and for data too unless there is another one for that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<MemoryCache>,
    /// Only beside `cache`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_cache: Option<MemoryCache>,
    /// Of a RISC-V core, if the package says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycles: Option<CoreCycles>,
    /// Where the units of the chip take their own time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<UnitBus>,
    /// Files compiled into every firmware for this chip.
    pub startup: Vec<String>,
    pub linker_script: String,
    /// The same for a program that is loaded into the RAM, on a chip that can take one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_script: Option<String>,
    /// Who in the chip puts such a program there, through a serial port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom_loader: Option<RomLoader>,
    /// The number of its family in files of the format UF2, which such a chip takes as a USB drive:
    /// https://github.com/microsoft/uf2
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uf2: Option<u32>,
    /// The start-up code and the drivers can also be compiled for the computer that plays the device, see
    /// `crates/nihilo-native/rt/nh_native.h`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub native: bool,
    /// Directory added to the firmware include path.
    pub include: String,
    pub cflags: Vec<String>,
    /// Command that writes `{image}` into the chip, for a tool that everybody can get.
    pub program: Option<String>,
    /// What that tool needs beside a computer, by the name under which it is sold.
    pub programmer: Option<String>,
    /// The same two for a program that is loaded into the RAM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_program: Option<(String, Option<String>)>,
}

/// The boot loader that ST has put into a chip, as AN3155 describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomLoader {
    /// The number of the chip in its answer to Get ID.
    pub chip: u32,
    /// The RAM into which it writes.
    pub ram: MemoryRange,
}

// ---------------------------------------------------------------------------
// Geometry. Millimetres, x right, y up, seen from the side the part is on. The
// origin is where the package puts it.

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Footprint {
    pub name: String,
    pub pads: Vec<Pad>,
    /// Paste on pads that are not [`Pad::paste`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<PasteWindow>,
    /// Area this part needs on the surface of the board, the pin-1 mark
    /// included. A module that stands above the board needs only its feet.
    pub courtyard: RectMm,
    /// Silkscreen strokes.
    pub silk: Vec<SilkLine>,
    /// Filled dot of [`PIN1_DOT_MM`] beside pin 1 or the cathode. When it and the
    /// placement list disagree, the factory believes the dot.
    pub pin1_mark: Option<(f64, f64)>,
    /// For parts that must sit at the board edge.
    pub edge: Option<EdgeMount>,
    /// Places without copper, on the side of the part.
    pub keepouts: Vec<Keepout>,
    /// Body, where it is not [`PartDef::body`]: an 0805 capacitor is larger than
    /// an 0603.
    pub body: Option<Body>,
}

/// A hole no wider than this may be in a pad that leads heat into the board: little solder
/// runs into it (TI, SLOA122, "QFN layout guidelines").
pub const THERMAL_DRILL_MM: f64 = 0.3;

impl Footprint {
    /// The largest of the pads of the same number: a large one may be drawn in pieces, for the
    /// paste or beside holes.
    fn whole<'a>(&'a self, pad: &'a Pad) -> &'a Pad {
        let same = self.pads.iter().filter(|p| p.kind == PadKind::Smd && !p.num.is_empty() && p.num == pad.num);
        same.fold(pad, |a, b| if b.w * b.h > a.w * a.h { b } else { a })
    }

    /// Whether a pad is all of the copper that its number stands for, not a piece of it.
    pub fn is_whole(&self, pad: &Pad) -> bool {
        std::ptr::eq(self.whole(pad), pad)
    }

    /// Whether a pad is by far the largest of its part, or a piece of that: on the surface, and
    /// more than twice as large as every other one.
    pub fn is_tab(&self, pad: &Pad) -> bool {
        let pad = self.whole(pad);
        let mut others = self.pads.iter().filter(|p| p.kind == PadKind::Smd && p.num != pad.num).peekable();
        pad.kind == PadKind::Smd && others.peek().is_some() && others.all(|p| 2.0 * p.w * p.h < pad.w * pad.h)
    }

    /// Whether a pad lies below the chip to lead its heat away: a tab with pins on two opposite
    /// sides of it.
    pub fn is_thermal(&self, pad: &Pad) -> bool {
        let pad = self.whole(pad);
        let others = || self.pads.iter().filter(|p| p.kind == PadKind::Smd && p.num != pad.num);
        let beyond = |side: f64, at: fn(&Pad) -> f64, half: f64| others().any(|p| side * (at(p) - at(pad)) > half);
        let between = |at: fn(&Pad) -> f64, half: f64| beyond(1.0, at, half) && beyond(-1.0, at, half);
        self.is_tab(pad) && (between(|p| p.x, pad.w / 2.0) || between(|p| p.y, pad.h / 2.0))
    }
}

/// Diameter of the dot at [`Footprint::pin1_mark`].
pub const PIN1_DOT_MM: f64 = 0.4;

/// Copper that must not run here. The pads of the part itself are not meant.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keepout {
    pub area: RectMm,
    pub tracks: bool,
    pub vias: bool,
    pub pour: bool,
    /// Down to the other side of the board, as below an antenna.
    pub through: bool,
}

impl Keepout {
    /// Whether it means the copper on this face, or inside the board for `None`, of a part that lies on `own`.
    /// Where no copper at all may be, the part minds copper and not what touches its underside: then
    /// none may be inside either.
    pub fn means(&self, own: Face, face: Option<Face>) -> bool {
        match face {
            Some(face) => face == own || self.through,
            None => self.tracks && self.vias && self.pour,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RectMm {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl RectMm {
    pub fn centered(w: f64, h: f64) -> Self {
        RectMm { x0: -w / 2.0, y0: -h / 2.0, x1: w / 2.0, y1: h / 2.0 }
    }
    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SilkLine {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub width_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadKind {
    Smd,
    /// Plated through hole.
    Tht,
    /// Plated hole in a surface pad with the same number that leads heat and current
    /// through the board. No wire goes in, and the mask covers it on the other side.
    Via,
    /// Unplated hole, no copper.
    Npth,
}

impl PadKind {
    /// The part itself is soldered to it.
    pub fn is_land(self) -> bool {
        matches!(self, PadKind::Smd | PadKind::Tht)
    }
    /// A hole with copper on its wall.
    pub fn is_plated(self) -> bool {
        matches!(self, PadKind::Tht | PadKind::Via)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadShape {
    Rect,
    /// Corner radius is 25 % of the short side.
    RoundRect,
    Oval,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// Pad number as printed in the datasheet; empty for mechanical holes.
    pub num: String,
    pub kind: PadKind,
    pub shape: PadShape,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Drill size; the two values differ for a slot.
    pub drill: Option<(f64, f64)>,
    /// Solder paste is printed on this pad, as large as the pad is.
    pub paste: bool,
}

/// An opening of the stencil that is smaller than its pad. On one large opening the part
/// would float, and what evaporates from the paste would find no way out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PasteWindow {
    /// Index in [`Footprint::pads`].
    pub pad: usize,
    pub area: RectMm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    /// Positive y.
    Top,
    /// Negative y.
    Bottom,
}

/// The part reaches over the board edge. In the footprint's own frame the edge
/// is the line at `offset_mm` from the origin towards `faces`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeMount {
    pub faces: Side,
    pub offset_mm: f64,
}

/// What a camera sees, in the axes of its part: z up from the surface that it stands on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lens {
    /// The glass. All that it sees is seen from here.
    pub at_mm: (f64, f64, f64),
    /// A unit vector into the picture.
    pub out: (f64, f64, f64),
    /// And one towards the upper edge of the picture.
    pub up: (f64, f64, f64),
    /// Angles across the whole picture and up, as its maker gives them.
    pub view_deg: (f64, f64),
    /// Of the whole picture, across and up.
    pub pixels: (u32, u32),
    /// The first is what somebody gets who does not ask.
    pub modes: Vec<PictureMode>,
    /// From where to where it is sharp; without an end as far as one can see.
    pub sharp_mm: Option<(f64, Option<f64>)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Sensitivity>,
}

/// What light does to a camera. Without these numbers its pictures are as clean and as bright as a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensitivity {
    /// So much light on something white, for so long, fills its pixels at gain 1, lx s.
    pub white_lxs: f64,
    /// By how much a pixel that is just full differs from picture to picture, as a share of full: the scatter of the light itself,
    /// which grows with the root of the light and, of a pixel as bright, with the root of the gain.
    pub noise: f64,
    pub gain_max: f64,
}

/// One kind of picture that a camera gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureMode {
    pub pixels: (u32, u32),
    /// Pictures a second.
    pub hertz: f64,
    /// If the document says what is left of the whole picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_deg: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// Width (x), depth (y) and height (z) of the bounding box.
    pub size_mm: (f64, f64, f64),
    /// Centre of the body relative to the footprint origin; z is the gap
    /// between board and body.
    pub offset_mm: (f64, f64, f64),
    /// How far leads reach below the surface the part stands on.
    pub leads_mm: f64,
    /// `#rrggbb`, for the viewer.
    pub color: String,
    pub openings: Vec<Opening>,
}

impl Body {
    /// Highest point above the board.
    pub fn top_mm(&self) -> f64 {
        self.offset_mm.2 + self.size_mm.2
    }
    /// Where its longest shaft ends above the board; 0 without one.
    pub fn tip_mm(&self) -> f64 {
        self.openings.iter().filter(|o| o.kind == OpeningKind::Shaft).map(|o| o.at_mm.2).fold(0.0, f64::max)
    }
    /// A window as large as the part lets it reach through the lid, as pin
    /// headers do. Such a part does not make the enclosure taller.
    pub fn reaches_through_lid(&self) -> bool {
        let covers =
            |at: f64, size: f64, centre: f64, body: f64| at - size / 2.0 <= centre - body / 2.0 && at + size / 2.0 >= centre + body / 2.0;
        self.openings.iter().any(|o| {
            o.kind == OpeningKind::Window
                && covers(o.at_mm.0, o.size_mm.0, self.offset_mm.0, self.size_mm.0)
                && covers(o.at_mm.1, o.size_mm.1, self.offset_mm.1, self.size_mm.1)
        })
    }
}

/// What the enclosure must leave open for this part.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub kind: OpeningKind,
    /// Centre relative to the footprint origin. z is above the board surface; for
    /// a button it is the top of the actuator at rest, for a shaft its tip.
    pub at_mm: (f64, f64, f64),
    /// Width and height of the opening. Of a round one the smaller of both is the
    /// diameter.
    pub size_mm: (f64, f64),
    /// How far a plug that is in stands beyond `at_mm`, away from the part, without its cable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugged_mm: Option<f64>,
}

impl Opening {
    /// Width and height that are cut out: both are the diameter of a round one.
    pub fn clear_mm(&self) -> (f64, f64) {
        let (w, h) = self.size_mm;
        if self.kind.is_round() { (w.min(h), w.min(h)) } else { (w, h) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    /// Hole in the side wall the part faces (see [`EdgeMount`]).
    Plug,
    /// Rectangular window in the lid.
    Window,
    /// Round hole in the lid for a finger or a plunger.
    Button,
    /// Round hole in the lid through which a shaft comes out, for a knob.
    Shaft,
    /// Small round hole in the lid for light.
    Light,
    /// Air slots in the lid above the part.
    Vent,
    /// Small sound hole pattern in the lid.
    Sound,
}

impl OpeningKind {
    pub fn is_round(self) -> bool {
        matches!(self, OpeningKind::Button | OpeningKind::Shaft | OpeningKind::Light | OpeningKind::Sound)
    }
}

// ---------------------------------------------------------------------------
// Commerce

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    #[default]
    Active,
    NotRecommended,
    Obsolete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handling {
    /// It bears the oven once, so its side of the board is the last to go through.
    Once,
    /// It bears more, and its maker wants it in the last pass all the same.
    Last,
    NoWash,
    /// The cover or membrane over its opening stays where it is, and dry.
    LeaveCover,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sourcing {
    pub maker: String,
    pub mpn: String,
    /// LCSC catalog number, e.g. `C165948`.
    pub lcsc: Option<String>,
    /// The shop that sells it, if it is none of the assembler's parts.
    #[serde(default)]
    pub supplier: Option<String>,
    /// `(minimum quantity, unit price in USD)`, ascending by quantity.
    pub price_usd: Vec<(u32, f64)>,
    pub lifecycle: Lifecycle,
    pub datasheet: Option<String>,
    /// Date the price was looked up, `YYYY-MM-DD`.
    pub as_of: Option<String>,
    /// On the assembly line without a loading fee.
    pub basic: bool,
    /// Only the assembler's dearer service places it.
    pub standard_only: bool,
    /// Fitted by hand after soldering: bought, but not in the assembler's files.
    pub by_hand: bool,
    pub cpl: Option<CplFrame>,
    /// What a wrong angle does, or why it is easily overlooked.
    pub look_for: Option<String>,
    /// Takes up so much water from the air that it is dried before soldering.
    pub bake: bool,
    /// What whoever solders and cleans the board must not do to it.
    #[serde(default)]
    pub handling: Vec<Handling>,
    /// What to mind when soldering it by hand.
    pub fitting: Option<String>,
    /// Whoever builds the device has it already: nobody buys it, and the assembler does not get it.
    #[serde(default)]
    pub owned: bool,
}

/// How the assembler's drawing of a part number lies on our land pattern: its
/// centre, and the angle to add. It belongs to the number, not to the package:
/// two makers of the same SOT-23-5 can need different angles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CplFrame {
    pub x_mm: f64,
    pub y_mm: f64,
    pub rot_deg: f64,
    pub proof: CplProof,
}

/// How sure the angle is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CplProof {
    /// Nobody has compared anything: it is the angle that most parts in such a case have.
    Guessed,
    /// Two drawings were compared.
    #[default]
    Compared,
    /// A part that the assembler draws alike lay right in its preview.
    Alike,
    /// This very number lay right in its preview.
    Seen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Accessory {
    pub count: u32,
    pub brief: String,
    pub source: Sourcing,
}

/// The housing at the end of a cable, or the contact that is crimped to a wire of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mate {
    /// One for each contact that gets a wire, else one for the plug.
    pub each: bool,
    pub brief: String,
    pub source: Sourcing,
}

impl Sourcing {
    /// Pieces one has to buy to get `needed`.
    pub fn buy(&self, needed: u32) -> u32 {
        self.price_usd.first().map_or(needed, |(least, _)| needed.max(*least))
    }
    /// Unit price when buying `quantity` pieces.
    pub fn unit_price(&self, quantity: u32) -> Option<f64> {
        let fits = self.price_usd.iter().rev().find(|(q, _)| *q <= quantity.max(1));
        fits.or(self.price_usd.first()).map(|(_, p)| *p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sides of a connection, `board.h` and the checks go by the name of a role.
    #[test]
    fn roles_of_interfaces() {
        for i in Interface::ALL {
            assert_eq!(Interface::parse(&i.name().to_uppercase()), Some(i));
            let names: Vec<&str> = i.roles().iter().map(|r| r.name).collect();
            assert!(!names.is_empty() && names.iter().enumerate().all(|(k, n)| !names[..k].contains(n)), "{names:?}");
            assert!(i.roles().iter().any(|r| r.needed) || i == Interface::Uart, "{}", i.name());
        }
        assert_eq!((Interface::Spi.flow("miso"), Interface::Spi.flow("mi")), (Some(Flow::Reads), None));
    }

    #[test]
    fn price_breaks() {
        let s = Sourcing { price_usd: vec![(1, 1.0), (10, 0.5), (100, 0.2)], ..Default::default() };
        assert_eq!(s.unit_price(1), Some(1.0));
        assert_eq!(s.unit_price(99), Some(0.5));
        assert_eq!(s.unit_price(5000), Some(0.2));
        // Below the first break you still pay the first price.
        let reel = Sourcing { price_usd: vec![(100, 0.01)], ..Default::default() };
        assert_eq!(reel.unit_price(5), Some(0.01));
        assert_eq!((reel.buy(5), reel.buy(250), s.buy(7)), (100, 250, 7));
        assert_eq!(Sourcing::default().unit_price(5), None);
    }

    #[test]
    fn thermal_pads() {
        let pad = |num: &str, at: (f64, f64), size: (f64, f64)| Pad {
            num: num.into(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            x: at.0,
            y: at.1,
            w: size.0,
            h: size.1,
            drill: None,
            paste: true,
        };
        let which = |pads: Vec<Pad>| {
            let fp = Footprint { pads, ..Default::default() };
            fp.pads.iter().filter(|p| fp.is_thermal(p)).map(|p| p.num.clone()).collect::<Vec<_>>()
        };
        let row = |x: f64, first: usize, n: usize| -> Vec<Pad> {
            (0..n).map(|i| pad(&(first + i).to_string(), (x, 0.95 * i as f64 - 0.475 * (n - 1) as f64), (1.1, 0.6))).collect()
        };
        // Two rows of pins with a pad between them, with the paste in a window, and without it.
        let so = [row(-2.7, 1, 4), row(2.7, 5, 4)].concat();
        let below = [pad("9", (0.0, 0.0), (2.4, 3.1)), pad("9", (0.0, 0.0), (1.8, 1.8))];
        assert_eq!(which([so.clone(), below.to_vec()].concat()), ["9", "9"]);
        // A large one takes its paste through several windows, each hardly larger than a pin.
        let windows = [-0.8, 0.8].map(|y| pad("9", (0.0, y), (1.4, 0.7)));
        assert_eq!(which([so.clone(), below[..1].to_vec(), windows.to_vec()].concat()), ["9", "9", "9"]);
        assert_eq!(which(so), [""; 0]);
        // The middle pin of three is between others, but no larger; the tab of a transistor
        // has pins on one side only.
        assert_eq!(which([row(-1.3, 1, 3), row(1.3, 4, 3)].concat()), [""; 0]);
        assert_eq!(which([row(-4.0, 1, 3), vec![pad("4", (2.0, 0.0), (6.0, 5.4))]].concat()), [""; 0]);
    }
}
