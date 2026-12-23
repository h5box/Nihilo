//! What the factory is asked for: how many boards, and which of its two services puts
//! the parts on. The rules are in docs/FAB.md under "Cost".

use crate::assembly::{Placed, designators, placed};
use crate::gerber::number;
use nihilo_ir::*;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Economic,
    Standard,
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Service::Economic => "Economic",
            Service::Standard => "Standard",
        }
    }
}

/// An order for enough boards to build `devices` devices.
pub struct Order<'a> {
    pub d: &'a Design,
    pub devices: u32,
    /// Bare boards to buy.
    pub boards: u32,
    /// None when there is nothing the assembler could fit.
    pub assembly: Option<Assembly<'a>>,
}

pub struct Assembly<'a> {
    pub service: Service,
    /// Why it is this service, to be put in brackets.
    pub why: String,
    pub sides: Vec<Layer>,
    /// Boards that get parts.
    pub boards: u32,
    pub placed: Vec<Placed<'a>>,
}

impl<'a> Order<'a> {
    pub fn new(d: &'a Design, l: &'a Layout, devices: u32) -> Order<'a> {
        let devices = devices.max(1);
        let placed = placed(d, l);
        let assembly = (!placed.is_empty()).then(|| Assembly::new(d, placed, devices));
        // Special offers are for 5 and for 10, and fewer than 5 are not sold.
        let boards = match devices {
            ..=5 => 5,
            6..=10 => 10,
            more => more,
        };
        Order { d, devices, boards, assembly }
    }
}

const TIN: &[Finish] = &[Finish::Hasl, Finish::LeadedHasl];
const ANY: &[Finish] = &[Finish::Hasl, Finish::LeadedHasl, Finish::Enig];

/// Thickness, colours, finishes, how many.
type Taken = (f64, &'static [&'static str], &'static [Finish], RangeInclusive<u32>);

/// Boards the Economic service takes.
const ECONOMIC: &[Taken] = &[
    (0.8, &["green"], TIN, 2..=30),
    (1.0, &["green", "black"], TIN, 2..=30),
    (1.2, &["green", "black"], TIN, 2..=30),
    (1.6, &["green"], ANY, 2..=50),
    (1.6, &["black"], TIN, 2..=50),
    (1.6, &["blue", "purple"], TIN, 5..=30),
    (1.6, &["red", "white"], &[Finish::LeadedHasl], 5..=30),
];
/// Shorter and longer side of the smallest and the largest board, in millimetres.
const ECONOMIC_MM: [(f64, f64); 2] = [(10.0, 10.0), (470.0, 500.0)];
/// The Standard service brings smaller boards to this size with its rails.
pub const STANDARD_MM: [(f64, f64); 2] = [(70.0, 70.0), (460.0, 500.0)];
/// Neither service puts parts on a single board.
const LEAST_ASSEMBLED: u32 = 2;

impl<'a> Assembly<'a> {
    fn new(d: &Design, placed: Vec<Placed<'a>>, devices: u32) -> Assembly<'a> {
        let b = &d.board;
        let sides: Vec<Layer> = Layer::ALL.into_iter().filter(|s| placed.iter().any(|p| p.at.layer == *s)).collect();
        let mut against = Vec::new();
        if sides.len() > 1 {
            against.push("parts on both sides".to_string());
        }
        let special: Vec<Placed> = placed.iter().filter(|p| p.part.source.standard_only).copied().collect();
        if !special.is_empty() {
            against.push(format!("only this service places {}", designators(&special, ", ")));
        }
        let look = format!("{} boards of {} mm with {}", b.color, number(b.thickness_mm), finish(b.finish));
        let taken = ECONOMIC.iter().find(|(mm, colors, finishes, _)| {
            (mm - b.thickness_mm).abs() < 1e-6 && colors.contains(&b.color.as_str()) && finishes.contains(&b.finish)
        });
        let boards = devices.max(LEAST_ASSEMBLED);
        // A few more boards than needed are cheaper than the dearer service.
        let mut economic = boards;
        match taken.map(|t| &t.3) {
            None => against.push(format!("the Economic one does not take {look}")),
            Some(numbers) if boards > *numbers.end() => {
                against.push(format!("the Economic one takes at most {} {look}", numbers.end()));
            }
            Some(numbers) => economic = boards.max(*numbers.start()),
        }
        let (short, long) = (b.width_mm.min(b.height_mm), b.width_mm.max(b.height_mm));
        let [least, most] = ECONOMIC_MM;
        if short < least.0 || short > most.0 || long > most.1 {
            against.push(format!("the Economic one takes boards from {} x {} to {} x {} mm", least.0, least.1, most.0, most.1));
        }
        if against.is_empty() {
            let why = "parts on one side, all of them allowed there, on a board it takes".into();
            return Assembly { service: Service::Economic, why, sides, boards: economic, placed };
        }
        Assembly { service: Service::Standard, why: against.join("; "), sides, boards, placed }
    }
}

pub fn finish(f: Finish) -> &'static str {
    match f {
        Finish::Hasl => "lead-free tin",
        Finish::LeadedHasl => "leaded tin",
        Finish::Enig => "gold",
    }
}
