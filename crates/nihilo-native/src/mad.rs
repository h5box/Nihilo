//! A machine whose controllers have all lost their minds: `fw/mad.c` in each of them, which does with every pin
//! what it is told from outside.

use crate::body::Driven;
use crate::build::{Image, build_driven};
use crate::elf::Elf;
use crate::firmware::{Firmware, build_firmware};
use crate::machine::Stand;
use crate::session::{Session, SessionOptions};
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, Fidelity, FirmwareSpec, PartId, PinKind};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};

/// What a pin does; the numbers of `fw/mad.c`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// An input.
    Open = 0,
    /// An input with its pull-up.
    Pulled = 1,
    Low = 2,
    High = 3,
    /// 25 kHz, as long high as low.
    Toggles = 4,
    /// The same, high while the others are low.
    Opposite = 5,
    /// 1 kHz, as long high as low, for runs that last seconds: a circuit takes as long for each edge as for a millisecond of rest.
    Slow = 6,
    SlowOpposite = 7,
}

/// Under this name no project has a file: it does not lie below any.
const SOURCE: &str = "nihilo-mad/mad.c";

/// A controller, and what of it is wired to anything and can be driven.
#[derive(Clone, Debug)]
pub struct MadChip {
    pub part: PartId,
    /// Indices into the pins of its package.
    pub pins: Vec<usize>,
    /// Those that are wired and could be driven, but not through `hal.h`: reset, debugger, some that choose how it starts.
    pub others: Vec<usize>,
    /// Where `mad_does` and `mad_turns` lie in its RAM.
    does: u32,
    turns: u32,
}

pub struct Mad {
    image: Image,
    design: Design,
    pub chips: Vec<MadChip>,
}

impl Stand {
    /// The same machine with that firmware. It has no chips if nothing in it runs firmware, or drives a pin that is wired.
    pub fn mad(&self) -> Result<Mad, Diags> {
        Mad::build(&self.whole.project, &self.whole.design, Some(&self.whole.driven(&self.moving)?))
    }
}

impl Mad {
    /// The same of a single device, which moves no bodies.
    pub fn device(project: &Project, design: &Design) -> Result<Mad, Diags> {
        Mad::build(project, design, None)
    }

    fn build(project: &Project, sane: &Design, bodies: Option<&Driven>) -> Result<Mad, Diags> {
        let mut design = sane.clone();
        let mut chips: Vec<MadChip> = Vec::new();
        design.firmware = Vec::new();
        for (part, p) in sane.parts.iter().enumerate() {
            let def = sane.def(part);
            if !matches!(def.behavior.as_ref().map(|b| &b.kind), Some(BehaviorKind::Mcu(_))) {
                continue;
            }
            // `hal.h` knows the pins that some function of the package has.
            let known: BTreeSet<usize> =
                def.functions.iter().flat_map(|f| &f.maps).flat_map(|m| m.pins.iter().flatten()).copied().collect();
            let wired = |pin: &usize| p.pins[*pin].is_some_and(|n| sane.nets[n].pins.len() > 1);
            let drives = |pin: &usize| def.pins[*pin].kind.is_digital() && def.pins[*pin].kind != PinKind::Input;
            let (pins, others) = (0..def.pins.len()).filter(drives).filter(wired).partition::<Vec<usize>, _>(|pin| known.contains(pin));
            if pins.is_empty() {
                continue;
            }
            let list: Vec<String> = pins.iter().map(|pin| format!("HAL_PIN({})", def.pins[*pin].name)).collect();
            let defines = BTreeMap::from([("MAD_PINS".to_string(), list.join(","))]);
            design.firmware.push(FirmwareSpec { chip: part, sources: vec![SOURCE.into()], defines, ram: false });
            chips.push(MadChip { part, pins, others, does: 0, turns: 0 });
        }
        let mut project = project.clone();
        project.overlay.insert(SOURCE.into(), include_str!("../fw/mad.c").into());
        // Drivers of two units may have one name, and this firmware needs none.
        let mut bare = design.clone();
        bare.defs.iter_mut().for_each(|def| def.drivers.clear());
        let firmware = build_firmware(&project, &bare)?;
        for (chip, f) in chips.iter_mut().zip(&firmware) {
            (chip.does, chip.turns) = (address(f, "mad_does")?, address(f, "mad_turns")?);
        }
        let image = build_driven(&project, &design, &firmware, bodies)?;
        Ok(Mad { image, design, chips })
    }
}

fn address(f: &Firmware, name: &str) -> Result<u32, Diag> {
    let broken = |why: String| Diag::error("T001", format!("{}: {why}", f.elf.display()));
    let bytes = std::fs::read(&f.elf).map_err(|e| broken(e.to_string()))?;
    let elf = Elf::parse(&bytes).map_err(broken)?;
    let found = elf.symbols.iter().find(|s| s.name == name && s.defined);
    found.map(|s| s.address).ok_or_else(|| broken(format!("there is no `{name}` in it")))
}

impl Mad {
    /// Names everything that a run of it follows from.
    pub fn hash(&self) -> &str {
        &self.image.hash
    }

    /// Like [`Stand::start`]. All pins are open until somebody says what they do.
    pub fn start(&self, fidelity: Fidelity) -> Result<Session, Diag> {
        Session::start(&self.image, &self.design, &SessionOptions { fidelity, nodes: 1, chain: None })
    }

    /// From now on, and until the chip starts anew, its pins do this; parallel to [`MadChip::pins`].
    pub fn tell(&self, s: &mut Session, chip: usize, does: &[Does]) -> Result<(), Diag> {
        let c = &self.chips[chip];
        s.poke(None, c.part, c.does, &does.iter().map(|d| *d as u8).collect::<Vec<_>>())
    }

    /// Changes 50 000 times a second as long as the firmware of this chip runs. Without a supply it stays.
    pub fn turns(&self, s: &mut Session, chip: usize) -> Result<u32, Diag> {
        let c = &self.chips[chip];
        let bytes = s.peek(0, c.part, c.turns, 4)?;
        // All these chips are little-endian.
        Ok(bytes.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b)))
    }
}
