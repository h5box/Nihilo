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
    pub why: Both,
    pub sides: Vec<Face>,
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

    /// The copper of which nobody knows whether the service that was chosen takes it, and the same order with the one that takes any.
    pub fn in_doubt(&self) -> Option<(f64, Order<'a>)> {
        let a = self.assembly.as_ref().filter(|a| a.service == Service::Economic)?;
        let um = unlisted_copper(&self.d.board)?;
        let other = Assembly {
            service: Service::Standard,
            why: both("the Economic one does not take this copper", "经济型不接这种铜厚"),
            sides: a.sides.clone(),
            boards: self.devices.max(LEAST_ASSEMBLED),
            placed: a.placed.clone(),
        };
        Some((um, Order { assembly: Some(other), ..*self }))
    }
}

const TIN: &[Finish] = &[Finish::Hasl, Finish::LeadedHasl];
const ANY: &[Finish] = &[Finish::Hasl, Finish::LeadedHasl, Finish::Enig];

/// Thickness, colours, finishes, how many.
type Taken = (f64, &'static [&'static str], &'static [Finish], RangeInclusive<u32>);

/// Boards of two layers that the Economic service takes.
const ECONOMIC: &[Taken] = &[
    (0.8, &["green"], TIN, 2..=30),
    (1.0, &["green", "black"], TIN, 2..=30),
    (1.2, &["green", "black"], TIN, 2..=30),
    (1.6, &["green"], ANY, 2..=50),
    (1.6, &["black"], TIN, 2..=50),
    (1.6, &["blue", "purple"], TIN, 5..=30),
    (1.6, &["red", "white"], &[Finish::LeadedHasl], 5..=30),
];
/// Behind the rows of two layers the factory's table begins again at 1 mm: those of four.
const ECONOMIC_OF_FOUR: &[Taken] = &[(1.0, &["green"], TIN, 2..=30), (1.2, &["green"], TIN, 2..=50), (1.6, &["green"], ANY, 2..=50)];
/// Its last row, the only one with gold alone, which six layers need.
const ECONOMIC_OF_SIX: &[Taken] = &[(1.6, &["green"], &[Finish::Enig], 2..=30)];
/// Shorter and longer side of the smallest and the largest board, in millimetres.
const ECONOMIC_MM: [(f64, f64); 2] = [(10.0, 10.0), (470.0, 500.0)];
/// The table has no column for copper, and neither has any other public page of the factory: whether the Economic service takes another than this
/// nobody knows (https://jlcpcb.com/capabilities/pcb-assembly-capabilities, read on 2027-01-02).
const USUAL_COPPER_UM: f64 = 35.0;
/// The Standard service brings smaller boards to this size with its rails.
pub const STANDARD_MM: [(f64, f64); 2] = [(70.0, 70.0), (460.0, 500.0)];
/// Neither service puts parts on a single board.
const LEAST_ASSEMBLED: u32 = 2;

impl<'a> Assembly<'a> {
    fn new(d: &Design, placed: Vec<Placed<'a>>, devices: u32) -> Assembly<'a> {
        let b = &d.board;
        let sides: Vec<Face> = Face::ALL.into_iter().filter(|s| placed.iter().any(|p| p.at.face == *s)).collect();
        let mut against = Vec::new();
        if sides.len() > 1 {
            against.push(both("parts on both sides", "两面都有元件"));
        }
        let special: Vec<Placed> = placed.iter().filter(|p| p.part.source.standard_only).copied().collect();
        if !special.is_empty() {
            let names = designators(&special, ", ");
            against.push(both(format!("only this service places {names}"), format!("只有这种服务能贴 {names}")));
        }
        if !b.is_usual_build() {
            let name = b.pressed().map_or("", |s| s.name);
            against.push(both(
                format!("the Economic one takes no other build than the usual one, and this is {name}"),
                format!("经济型只接常规叠层，这里是 {name}"),
            ));
        }
        let mm = number(b.thickness_mm);
        let (many, many_zh) =
            if b.layers > 2 { (format!(" of {} layers", b.layers), format!("{} 层", b.layers)) } else { (String::new(), String::new()) };
        let look = format!("{} boards{many} of {mm} mm with {}", b.color, finish(b.finish).en);
        let look_zh = format!("{mm} mm 厚的{many_zh}{}{}板", colour_zh(&b.color), finish(b.finish).zh);
        let table = match b.layers {
            ..=2 => ECONOMIC,
            3..=4 => ECONOMIC_OF_FOUR,
            _ => ECONOMIC_OF_SIX,
        };
        let taken = table.iter().find(|(mm, colors, finishes, _)| {
            (mm - b.thickness_mm).abs() < 1e-6 && colors.contains(&b.color.as_str()) && finishes.contains(&b.finish)
        });
        let boards = devices.max(LEAST_ASSEMBLED);
        // A few more boards than needed are cheaper than the dearer service.
        let mut economic = boards;
        match taken.map(|t| &t.3) {
            None => against.push(both(format!("the Economic one does not take {look}"), format!("经济型不接{look_zh}"))),
            Some(numbers) if boards > *numbers.end() => {
                let most = numbers.end();
                against.push(both(format!("the Economic one takes at most {most} {look}"), format!("经济型最多接 {most} 块{look_zh}")));
            }
            Some(numbers) => economic = boards.max(*numbers.start()),
        }
        let (short, long) = (b.width_mm.min(b.height_mm), b.width_mm.max(b.height_mm));
        let [least, most] = ECONOMIC_MM;
        if short < least.0 || short > most.0 || long > most.1 {
            let (least, most) = (format!("{} x {}", least.0, least.1), format!("{} x {}", most.0, most.1));
            against.push(both(
                format!("the Economic one takes boards from {least} to {most} mm"),
                format!("经济型只接 {least} 到 {most} mm 的板"),
            ));
        }
        if against.is_empty() {
            let why = match unlisted_copper(b) {
                None => both(
                    "parts on one side, all of them allowed there, on a board it takes",
                    "元件都在一面，元件和电路板都在它的受理范围内",
                ),
                Some(um) => both(
                    format!("parts on one side, all of them allowed there, on a board it takes if it takes copper of {} um", number(um)),
                    format!("元件都在一面，元件和电路板都在它的受理范围内；接不接 {} um 铜厚，它的表里没写", number(um)),
                ),
            };
            return Assembly { service: Service::Economic, why, sides, boards: economic, placed };
        }
        let (en, zh): (Vec<String>, Vec<String>) = against.into_iter().map(|why| (why.en, why.zh)).unzip();
        Assembly { service: Service::Standard, why: both(en.join("; "), zh.join("；")), sides, boards, placed }
    }
}

/// The copper of a board if the table of the Economic service leaves open whether it takes that.
fn unlisted_copper(b: &BoardSpec) -> Option<f64> {
    ((b.copper_um - USUAL_COPPER_UM).abs() > 1e-6).then_some(b.copper_um)
}

pub fn finish(f: Finish) -> Both {
    match f {
        Finish::Hasl => both("lead-free tin", "无铅喷锡"),
        Finish::LeadedHasl => both("leaded tin", "有铅喷锡"),
        Finish::Enig => both("gold", "沉金"),
    }
}

pub fn colour_zh(name: &str) -> &str {
    match name {
        "green" => "绿色",
        "black" => "黑色",
        "blue" => "蓝色",
        "purple" => "紫色",
        "red" => "红色",
        "white" => "白色",
        "yellow" => "黄色",
        other => other,
    }
}

/// A piece of text in English and in Chinese.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Both {
    pub en: String,
    pub zh: String,
}

pub fn both(en: impl Into<String>, zh: impl Into<String>) -> Both {
    Both { en: en.into(), zh: zh.into() }
}

impl Both {
    pub fn then(self, more: Both) -> Both {
        Both { en: self.en + &more.en, zh: self.zh + &more.zh }
    }
}
