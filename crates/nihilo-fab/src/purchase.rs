//! Everything there is to buy, and who buys it.

use crate::assembly::{row, value};
use crate::cost::AS_OF;
use crate::gerber::number;
use crate::order::Order;
use nihilo_ir::*;
use std::collections::BTreeMap;

pub struct Purchase {
    /// The assembler buys and fits it as part of the order.
    pub by_assembler: bool,
    /// Counts and prices are those of this buyer alone.
    pub line: BomLine,
}

/// The parts for all devices. What the assembler fits in one place and a person in
/// another is there twice: they do not buy together.
pub fn parts(o: &Order) -> Vec<Purchase> {
    let fitted: Vec<&str> = o.assembly.iter().flat_map(|a| &a.placed).map(|p| p.part.refdes.as_str()).collect();
    let boards = o.assembly.as_ref().map_or(0, |a| a.boards);
    let pieces = accessories(o.d);
    let mut out = Vec::new();
    for all in o.d.bom(o.devices) {
        let (by_machine, by_hand): (Vec<String>, Vec<String>) = all.refdes.iter().cloned().partition(|r| fitted.contains(&r.as_str()));
        for (refdes, by_assembler, boards) in [(by_hand, false, o.devices), (by_machine, true, boards)] {
            if !refdes.is_empty() {
                let count = refdes.iter().map(|r| pieces.get(r).copied().unwrap_or(1)).sum();
                out.push(Purchase { by_assembler, line: priced(BomLine { refdes, count, ..all.clone() }, boards) });
            }
        }
    }
    // An accessory, `U3-1`, follows the part it goes with.
    let place = |p: &Purchase| (p.by_assembler, natural(owner(&p.line.refdes[0])), p.line.refdes[0].len());
    out.sort_by_key(place);
    out
}

/// How many pieces an accessory consists of, by designator.
fn accessories(d: &Design) -> BTreeMap<String, u32> {
    let of = |(id, p): (PartId, &Part)| {
        let named = |(i, a): (usize, &Accessory)| (format!("{}-{}", p.refdes, i + 1), a.count);
        d.def(id).accessories.iter().enumerate().map(named).collect::<Vec<_>>()
    };
    d.delivered_parts().flat_map(of).collect()
}

/// The part that `U3-1` goes with.
pub fn owner(refdes: &str) -> &str {
    refdes.split('-').next().unwrap_or(refdes)
}

/// Fills in how many pieces have to be bought for `boards` boards and what they cost.
pub fn priced(mut line: BomLine, boards: u32) -> BomLine {
    line.price(boards);
    line
}

/// What a person buys for the enclosure: the magnets that are glued into it, a line for each size. Nobody has looked up what
/// they cost.
pub fn magnets(d: &Design, devices: u32) -> Vec<BomLine> {
    let mut sizes: BTreeMap<String, u32> = BTreeMap::new();
    for m in d.enclosure.iter().flat_map(|e| &e.magnets) {
        *sizes.entry(format!("{} x {} mm", number(m.across_mm), number(m.thick_mm))).or_default() += 1;
    }
    let line = |(size, count)| {
        let source = Sourcing { mpn: size, ..Default::default() };
        priced(BomLine { description: "round magnet, for the enclosure".into(), source, count, ..Default::default() }, devices)
    };
    sizes.into_iter().map(line).collect()
}

/// The feet that stick below the enclosure, without a price as the magnets.
pub fn feet(d: &Design, devices: u32) -> Vec<BomLine> {
    let feet = d.enclosure.as_ref().and_then(|e| e.feet);
    let line = |f: Feet| {
        let source = Sourcing { mpn: format!("{} x {} mm", number(f.across_mm), number(f.thick_mm)), ..Default::default() };
        let description = "round foot of rubber that sticks, for the enclosure".into();
        priced(BomLine { description, source, count: 4, ..Default::default() }, devices)
    };
    feet.map(line).into_iter().collect()
}

/// The magnets that turn above chips.
pub fn shaft_magnets(d: &Design, devices: u32) -> Vec<BomLine> {
    let line = |m: &ShaftMagnet| {
        let size = match m.wide_mm {
            None => format!("{}, {}, magnetized across", m.size(), m.grade),
            Some(_) => format!("{}, {}, magnetized along the {} mm", m.size(), m.grade, m.across_mm),
        };
        let source = Sourcing { mpn: size, ..Default::default() };
        let description =
            format!("{}, for the shaft over {}", if m.wide_mm.is_some() { "block magnet" } else { "round magnet" }, d.parts[m.over].refdes);
        priced(BomLine { description, source, count: 1, ..Default::default() }, devices)
    };
    d.board.shaft_magnets.iter().map(line).collect()
}

/// The screws that close the enclosure, one line per thread. Their length is decided
/// where the enclosure is built, so not everybody knows it; the price hardly depends on it.
pub fn screws(d: &Design, devices: u32, length_mm: Option<f64>) -> Vec<BomLine> {
    let mut threads: BTreeMap<String, u32> = BTreeMap::new();
    for h in d.board.holes.iter().filter(|_| d.enclosure.is_some()) {
        *threads.entry(number(h.thread_mm)).or_default() += 1;
    }
    threads.into_iter().map(|(thread, count)| screw(&thread, length_mm, count, "for the enclosure", devices)).collect()
}

/// Two hold a door. They have the thread of those that close the enclosure.
pub fn door_screws(d: &Design, devices: u32, length_mm: Option<f64>) -> Vec<BomLine> {
    let doors = d.enclosure.as_ref().map_or(0, |e| e.doors.len() as u32);
    let first = d.board.holes.first().filter(|_| doors > 0);
    first.map(|h| screw(&number(h.thread_mm), length_mm, 2 * doors, "for the doors of the enclosure", devices)).into_iter().collect()
}

fn screw(thread: &str, length_mm: Option<f64>, count: u32, what: &str, devices: u32) -> BomLine {
    let length = length_mm.map_or(String::new(), |mm| format!(" x {} mm", number(mm)));
    let source = Sourcing {
        mpn: format!("M{thread}{length}"),
        // LCSC C39675880, M2.5 x 8 mm.
        price_usd: vec![(50, 0.0069), (500, 0.0064), (10_000, 0.0054)],
        as_of: Some(AS_OF.into()),
        ..Default::default()
    };
    priced(BomLine { description: format!("screw with a flat round head, {what}"), source, count, ..Default::default() }, devices)
}

/// `purchase.csv`
pub fn shopping_list(o: &Order, screw_mm: Option<f64>, door_mm: Option<f64>) -> String {
    let mut out = row([
        "Fitted by",
        "Designator",
        "Comment",
        "Description",
        "Per device",
        "Buy",
        "Unit USD",
        "Total USD",
        "Price from",
        "Maker",
        "Maker part #",
        "LCSC part #",
        "Supplier",
        "Datasheet",
    ]);
    let mut all = parts(o);
    let first_of_assembler = all.iter().position(|p| p.by_assembler).unwrap_or(all.len());
    let screws = screws(o.d, o.devices, screw_mm)
        .into_iter()
        .chain(door_screws(o.d, o.devices, door_mm))
        .chain(magnets(o.d, o.devices))
        .chain(feet(o.d, o.devices))
        .chain(shaft_magnets(o.d, o.devices))
        .map(|line| Purchase { by_assembler: false, line });
    all.splice(first_of_assembler..first_of_assembler, screws);
    for Purchase { by_assembler, line: b } in all {
        let s = &b.source;
        out += &row([
            match (by_assembler, s.owned) {
                (true, _) => "assembler",
                (false, true) => "you, who have it",
                (false, false) => "you",
            },
            &b.refdes.join(","),
            &b.value.map_or(s.mpn.clone(), |v| value(&v)),
            &b.description,
            &b.count.to_string(),
            &b.buy.to_string(),
            &b.unit_usd.map_or(String::new(), number),
            &b.usd.map_or(String::new(), number),
            s.as_of.as_deref().unwrap_or_default(),
            &s.maker,
            &s.mpn,
            s.lcsc.as_deref().unwrap_or_default(),
            s.supplier.as_deref().unwrap_or_default(),
            s.datasheet.as_deref().unwrap_or_default(),
        ]);
    }
    out
}
