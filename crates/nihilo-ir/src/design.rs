//! The elaborated device: a flat list of parts and nets plus every constraint
//! the source put on it. This is what all back ends compile from.

use crate::{Diag, Interface, PartClass, PartDef, PinDef, PinKind, Quantity, Range, Scenario, Side, Sourcing, Span};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type PartId = usize;
pub type NetId = usize;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub name: String,
    pub version: String,
    pub brief: String,
    /// Part types in use, each once.
    pub defs: Vec<PartDef>,
    /// Ordered by path, so output is stable under unrelated edits.
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    /// Index of the ground net.
    pub ground: NetId,
    pub functions: Vec<PinFunction>,
    pub buses: Vec<Bus>,
    pub board: BoardSpec,
    pub enclosure: Option<EnclosureSpec>,
    pub limits: Limits,
    pub firmware: FirmwareSpec,
    pub scenarios: Vec<Scenario>,
    pub search: SearchSpace,
    /// What inference added or decided, with reasons (`I` codes).
    pub notes: Vec<Diag>,
}

impl Design {
    pub fn def(&self, part: PartId) -> &PartDef {
        &self.defs[self.parts[part].def]
    }
    pub fn part_by_path(&self, path: &str) -> Option<PartId> {
        self.parts.iter().position(|p| p.path == path)
    }
    pub fn net_by_name(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|n| n.name == name)
    }
    pub fn net_of(&self, part: PartId, pin: &str) -> Option<NetId> {
        self.parts[part].pins[self.def(part).pin(pin)?]
    }
    pub fn footprint(&self, part: PartId) -> &crate::Footprint {
        &self.def(part).footprints[self.parts[part].footprint]
    }
    /// Parts that exist on the board: everything except the simulated harness.
    pub fn real_parts(&self) -> impl Iterator<Item = (PartId, &Part)> {
        self.parts.iter().enumerate().filter(|(id, _)| !self.def(*id).is_virtual())
    }
    pub fn mcu(&self) -> Option<PartId> {
        (0..self.parts.len()).find(|&p| self.def(p).class == PartClass::Mcu)
    }
    pub fn pins_on(&self, net: NetId) -> impl Iterator<Item = (PinRef, &PinDef)> {
        self.nets[net].pins.iter().map(|r| (*r, &self.def(r.part).pins[r.pin]))
    }
    /// `mcu.PD4`
    pub fn pin_path(&self, r: PinRef) -> String {
        format!("{}.{}", self.parts[r.part].path, self.def(r.part).pins[r.pin].name)
    }
    /// The net that powers a pin's I/O cell.
    pub fn supply_net(&self, r: PinRef) -> Option<NetId> {
        let def = self.def(r.part);
        let supply = def.pin(def.pins[r.pin].supply.as_deref()?)?;
        self.parts[r.part].pins[supply]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinRef {
    pub part: PartId,
    pub pin: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Unique, stable name: `usb.rcc1`.
    pub path: String,
    pub refdes: String,
    pub def: usize,
    /// Principal value of a passive (`1k`), for BOM, silkscreen and search.
    pub value: Option<Quantity>,
    /// Net per pin, parallel to `PartDef::pins`.
    pub pins: Vec<Option<NetId>>,
    pub source: Sourcing,
    /// Index into `PartDef::footprints`.
    pub footprint: usize,
    /// Electrical model with every parameter resolved to a number.
    pub elements: Vec<Element>,
    /// Instance parameters by name, in SI units.
    pub params: BTreeMap<String, Quantity>,
    /// Text parameters, e.g. `color`.
    pub options: BTreeMap<String, String>,
    pub hints: Vec<PlacementHint>,
    pub origin: Option<Span>,
    /// Inference rule that created this part (`I001`), if none did it is from
    /// source.
    pub inferred: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetKind {
    Ground,
    Power,
    Signal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub kind: NetKind,
    /// Declared nominal voltage of a supply net.
    pub volts: Option<f64>,
    pub pins: Vec<PinRef>,
    pub origin: Option<Span>,
}

// ---------------------------------------------------------------------------
// Electrical model

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Node {
    /// Pin index of the owning part.
    Pin(usize),
    /// Node inside the part.
    Internal(String),
}

/// One circuit primitive. A part is modelled as a few of these between its
/// pins. Parameters are addressable from outside as `part.element.param`, e.g.
/// `rled.r.ohms`, which is how search, tolerance analysis and attacks change a
/// circuit without recompiling it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub name: String,
    pub kind: ElementKind,
    pub nodes: Vec<Node>,
    /// Every parameter listed by [`ElementKind::params`] is present.
    pub params: BTreeMap<String, f64>,
    /// Parameters that follow a stimulus of the same part: param -> stimulus.
    pub bind: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    /// `a b`
    Resistor,
    /// `a b`
    Capacitor,
    /// `a b`
    Inductor,
    /// `anode cathode`
    Diode,
    /// `drain gate source`
    Nmos,
    /// `drain gate source`
    Pmos,
    /// `in out gnd enable`
    Ldo,
    /// `a b`: `ron` when `closed` is 1, `roff` when 0.
    Switch,
    /// `plus minus`: a voltage source behind a resistance.
    Supply,
    /// `plus minus`: draws `amps`, fading out linearly below `volts_min`.
    Load,
}

impl ElementKind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "resistor" => Self::Resistor,
            "capacitor" => Self::Capacitor,
            "inductor" => Self::Inductor,
            "diode" => Self::Diode,
            "nmos" => Self::Nmos,
            "pmos" => Self::Pmos,
            "ldo" => Self::Ldo,
            "switch" => Self::Switch,
            "supply" => Self::Supply,
            "load" => Self::Load,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Resistor => "resistor",
            Self::Capacitor => "capacitor",
            Self::Inductor => "inductor",
            Self::Diode => "diode",
            Self::Nmos => "nmos",
            Self::Pmos => "pmos",
            Self::Ldo => "ldo",
            Self::Switch => "switch",
            Self::Supply => "supply",
            Self::Load => "load",
        }
    }
    pub fn terminals(self) -> usize {
        match self {
            Self::Nmos | Self::Pmos => 3,
            Self::Ldo => 4,
            _ => 2,
        }
    }
    /// Parameter names with defaults. `None` means the source must give it.
    pub fn params(self) -> &'static [(&'static str, Option<f64>)] {
        match self {
            // `tc` is the temperature coefficient per °C around 25 °C.
            Self::Resistor => &[("ohms", None), ("tc", Some(0.0))],
            // Ceramics lose capacitance under voltage: at `v_half` volts, half of
            // it is left. 0 means constant.
            Self::Capacitor => &[("farads", None), ("esr", Some(0.0)), ("v_half", Some(0.0))],
            Self::Inductor => &[("henries", None), ("dcr", Some(0.0))],
            // Shockley diode with series resistance and constant junction
            // capacitance; `bv` 0 means no breakdown. `tc_v` shifts the forward
            // voltage in V/°C.
            Self::Diode => &[
                ("is", None),
                ("n", Some(1.0)),
                ("rs", Some(0.0)),
                ("cj", Some(0.0)),
                ("bv", Some(0.0)),
                ("rbv", Some(1.0)),
                ("tc_v", Some(-0.002)),
            ],
            // Level-1 square law; `kp` already includes W/L. The body diode
            // runs source->drain (NMOS) or drain->source (PMOS). `vto` of a
            // PMOS is given as a positive number.
            Self::Nmos | Self::Pmos => &[
                ("vto", None),
                ("kp", None),
                ("lambda", Some(0.0)),
                ("rds", Some(0.0)),
                ("cgs", Some(0.0)),
                ("cgd", Some(0.0)),
                ("cds", Some(0.0)),
                ("body_is", Some(1e-12)),
                ("body_n", Some(1.0)),
                ("body_rs", Some(0.01)),
            ],
            // Regulates `out` to `volts` while in-out exceeds
            // `dropout_ohms * I + dropout_volts`, draws `iq` from `in`. Off below
            // `en_volts` on enable. The current limit falls from `limit` at full
            // output to `short` at 0 V; `short` 0 means no foldback. `line` is
            // the share of input ripple that gets through.
            Self::Ldo => &[
                ("volts", None),
                ("dropout_ohms", None),
                ("dropout_volts", Some(0.0)),
                ("limit", None),
                ("short", Some(0.0)),
                ("iq", Some(0.0)),
                ("en_volts", Some(0.0)),
                ("out_ohms", Some(0.02)),
                ("line", Some(0.001)),
                ("soft_start", Some(0.0)),
            ],
            Self::Switch => &[("ron", Some(0.05)), ("roff", Some(1e9)), ("closed", Some(0.0))],
            Self::Supply => &[("volts", None), ("ohms", Some(0.1))],
            Self::Load => &[("amps", None), ("volts_min", Some(0.5))],
        }
    }
    /// SI unit of a parameter, for display and type checking.
    pub fn param_unit(self, param: &str) -> crate::Unit {
        use crate::Unit::*;
        match param {
            "ohms" | "esr" | "dcr" | "rs" | "rds" | "rbv" | "body_rs" | "dropout_ohms" | "out_ohms" | "ron"
            | "roff" => Ohm,
            "farads" | "cj" | "cgs" | "cgd" | "cds" => Farad,
            "henries" => Henry,
            "volts" | "bv" | "vto" | "dropout_volts" | "en_volts" | "volts_min" | "v_half" | "tc_v" => Volt,
            "amps" | "is" | "limit" | "short" | "iq" | "body_is" => Ampere,
            "soft_start" => Second,
            _ => One,
        }
    }
}

// ---------------------------------------------------------------------------
// Firmware binding

/// A resolved `mcu.pwm(buzz)`: which pins and which peripheral the compiler
/// picked. Exported to firmware through the generated `board.h`, so hardware
/// and firmware cannot disagree about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinFunction {
    pub part: PartId,
    /// The name given in source, e.g. `buzz`.
    pub label: String,
    pub interface: Interface,
    /// Role and pin index.
    pub pins: Vec<(String, usize)>,
    pub peripheral: String,
    pub channel: Option<u32>,
    pub remap: BTreeMap<String, u32>,
    pub attrs: BTreeMap<String, i64>,
}

/// Parts talking over a shared interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub interface: Interface,
    /// Label of the MCU function that owns the bus.
    pub name: String,
    pub nets: Vec<(String, NetId)>,
    /// `(part, port index)` of every member other than the MCU.
    pub members: Vec<(PartId, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FirmwareSpec {
    /// C sources relative to the project root. Empty for a device without
    /// firmware.
    pub sources: Vec<String>,
    pub defines: BTreeMap<String, String>,
}

// ---------------------------------------------------------------------------
// Mechanics

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardSpec {
    /// Outline is a rounded rectangle with its lower-left corner at (0, 0).
    pub width_mm: f64,
    pub height_mm: f64,
    pub corner_mm: f64,
    pub thickness_mm: f64,
    pub layers: u8,
    /// Copper thickness per layer, micrometres (35 = 1 oz).
    pub copper_um: f64,
    pub holes: Vec<BoardHole>,
    pub color: String,
    pub rules: DesignRules,
}

impl Default for BoardSpec {
    fn default() -> Self {
        BoardSpec {
            width_mm: 50.0,
            height_mm: 40.0,
            corner_mm: 2.0,
            thickness_mm: 1.6,
            layers: 2,
            copper_um: 35.0,
            holes: Vec::new(),
            color: "green".into(),
            rules: DesignRules::default(),
        }
    }
}

/// Unplated mounting hole.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub drill_mm: f64,
    /// Diameter kept free of parts and copper for the screw head.
    pub keepout_mm: f64,
}

/// What the layout must obey. Defaults sit comfortably inside what every
/// prototype factory accepts at its base price.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignRules {
    pub track_mm: f64,
    pub power_track_mm: f64,
    pub clearance_mm: f64,
    pub via_drill_mm: f64,
    pub via_mm: f64,
    /// Copper to board edge.
    pub edge_mm: f64,
    pub hole_to_hole_mm: f64,
    /// Copper to unplated hole.
    pub hole_clearance_mm: f64,
    pub mask_margin_mm: f64,
    pub silk_width_mm: f64,
    pub silk_text_mm: f64,
}

impl Default for DesignRules {
    fn default() -> Self {
        DesignRules {
            track_mm: 0.2,
            power_track_mm: 0.4,
            clearance_mm: 0.2,
            via_drill_mm: 0.3,
            via_mm: 0.6,
            edge_mm: 0.3,
            hole_to_hole_mm: 0.5,
            hole_clearance_mm: 0.25,
            mask_margin_mm: 0.05,
            silk_width_mm: 0.15,
            silk_text_mm: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementHint {
    /// Exact position of the origin, board coordinates.
    At { x_mm: f64, y_mm: f64, rot_deg: f64 },
    /// Reaches through this edge, optionally with its origin at `at_mm` along it.
    Edge { side: Side, at_mm: Option<f64> },
    /// Close to a pin (or the whole part when `pin` is `None`).
    Near { part: PartId, pin: Option<usize>, within_mm: f64 },
    /// Keep away from a part, e.g. a thermometer from a regulator.
    Away { part: PartId, at_least_mm: f64 },
    /// Mount on the solder side.
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnclosureSpec {
    pub wall_mm: f64,
    /// Air gap between board edge and wall.
    pub gap_mm: f64,
    /// Space under the board for solder joints.
    pub below_mm: f64,
    /// Air above the tallest part.
    pub above_mm: f64,
    pub corner_mm: f64,
    pub material: String,
    pub color: String,
}

impl Default for EnclosureSpec {
    fn default() -> Self {
        EnclosureSpec {
            wall_mm: 2.0,
            gap_mm: 0.4,
            below_mm: 3.0,
            above_mm: 0.8,
            corner_mm: 3.0,
            material: "PLA".into(),
            color: "#2b2f36".into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Intent

/// The business and physical envelope the human sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// Pieces to build; prices are taken at this quantity.
    pub quantity: u32,
    /// Maximum cost of one finished device, USD.
    pub cost_usd: Option<f64>,
    pub ambient_c: Range,
    /// Maximum average supply current, amperes.
    pub supply_amps: Option<f64>,
    /// Maximum outer size (x, y, z).
    pub size_mm: Option<(f64, f64, f64)>,
    /// Maximum junction temperature margin is taken from each part; this caps
    /// the hottest spot on the board surface.
    pub board_c: Option<f64>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            quantity: 5,
            cost_usd: None,
            ambient_c: Range::new(0.0, 40.0),
            supply_amps: None,
            size_mm: None,
            board_c: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchSpace {
    pub vars: Vec<SearchVar>,
    pub goals: Vec<Goal>,
}

/// A part value `evolve` may change. Every choice exists in the catalog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchVar {
    pub part: PartId,
    pub choices: Vec<SearchChoice>,
    pub origin: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchChoice {
    pub value: Quantity,
    pub source: Sourcing,
    pub footprint: usize,
    /// Same shape as `Part::elements`, with this value resolved.
    pub elements: Vec<Element>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub metric: Metric,
    pub sense: Sense,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Sense {
    Minimize,
    Maximize,
    /// Hard constraint.
    Within(Range),
}

/// Something measurable about a candidate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Metric {
    /// Material cost of one device, USD.
    Cost,
    /// Number of distinct BOM lines.
    BomLines,
    /// Average supply current over all scenarios, amperes.
    SupplyCurrent,
    /// Average current through a part while a scenario runs.
    PartCurrent { part: PartId },
    /// Peak current through a part.
    PartPeakCurrent { part: PartId },
    /// 10-90 % rise time of a net, seconds.
    RiseTime { net: NetId },
    /// Largest deviation of a supply net from its nominal voltage, volts.
    Ripple { net: NetId },
}

/// Which side of a two-pin part a net is on.
pub fn other_pin(pin: usize) -> usize {
    1 - pin
}

impl Net {
    pub fn is_supply(&self) -> bool {
        self.kind != NetKind::Signal
    }
}

impl PinDef {
    /// A pin with only a name, a pad and a kind.
    pub fn new(name: &str, pad: &str, kind: PinKind) -> PinDef {
        PinDef {
            name: name.into(),
            pads: vec![pad.into()],
            kind,
            supply: None,
            operating: None,
            absolute: None,
            absolute_over_supply: None,
            vih: None,
            vil: None,
            drive_ohms: None,
            pull_ohms: None,
            max_amps: None,
            leakage_amps: None,
            farads: None,
            required: false,
        }
    }
}
