//! What a machine of several boards costs: every kind of board is an order of its own at the
//! factory, and what a person buys and fits is bought once for all of them.

use crate::assembly::row;
use crate::bodies::Bodies;
use crate::cost::{AS_OF, work};
use crate::gerber::number;
use crate::order::Order;
use crate::purchase::{Purchase, door_screws, feet, magnets, parts, priced, screws, shaft_magnets};
use nihilo_ir::*;
use serde::Serialize;

/// One kind of board in a machine.
pub struct Job<'a> {
    /// As the order is called: the name of the project, usually.
    pub name: &'a str,
    pub d: &'a Design,
    pub l: &'a Layout,
    /// What belongs to one of them.
    pub bodies: Bodies,
    /// How many of them one machine has.
    pub each: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MachineCost {
    /// Machines.
    pub quantity: u32,
    pub orders: Vec<BoardOrder>,
    pub parts: Vec<SharedPart>,
    /// Everything for all machines, without shipping, customs and taxes.
    pub usd: f64,
    /// Oldest date among the prices used.
    pub as_of: String,
}

/// An order at the factory.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BoardOrder {
    pub name: String,
    /// How many the machines need.
    pub needed: u32,
    /// How many boards the factory makes, and how many of them get parts.
    pub boards: u32,
    pub assembled: u32,
    /// None when nobody but a person fits parts.
    pub service: Option<&'static str>,
    /// Boards, work and printed plastic.
    pub work_usd: f64,
    /// Parts that the factory buys and fits.
    pub parts_usd: f64,
}

/// A part, on whatever boards it is.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SharedPart {
    pub by_assembler: bool,
    pub description: String,
    pub source: Sourcing,
    /// Name of the order, pieces on one board of it.
    pub on: Vec<(String, u32)>,
    /// Pieces in one machine.
    pub count: u32,
    /// Pieces to buy for all machines, smallest orders included.
    pub buy: u32,
    /// None when no price is known: the sum lacks it.
    pub usd: Option<f64>,
}

/// What `machines` machines cost. The factory buys the parts of every order for itself, so only
/// what a person buys gets the price of the larger number.
pub fn machine_cost(jobs: &[Job], machines: u32) -> MachineCost {
    let machines = machines.max(1);
    let (mut orders, mut shared) = (Vec::new(), Vec::<SharedPart>::new());
    let mut days = Vec::new();
    for job in jobs.iter().filter(|j| j.each > 0) {
        let needed = job.each.saturating_mul(machines);
        let order = Order::new(job.d, job.l, needed);
        let charges = work(&order, &job.bodies);
        days.extend(charges.iter().map(|c| c.as_of.unwrap_or(AS_OF).to_string()));
        let mut parts_usd = 0.0;
        let screws = screws(job.d, needed, None)
            .into_iter()
            .chain(door_screws(job.d, needed, None))
            .chain(magnets(job.d, needed))
            .chain(feet(job.d, needed))
            .chain(shaft_magnets(job.d, needed))
            .map(|line| Purchase { by_assembler: false, line });
        for Purchase { by_assembler, line } in parts(&order).into_iter().chain(screws) {
            if by_assembler {
                parts_usd += line.usd.unwrap_or_default();
            }
            let same = |p: &SharedPart| p.by_assembler == by_assembler && p.source == line.source && p.description == line.description;
            let i = shared.iter().position(same).unwrap_or_else(|| {
                let (description, source) = (line.description.clone(), line.source.clone());
                shared.push(SharedPart { by_assembler, description, source, on: Vec::new(), count: 0, buy: 0, usd: Some(0.0) });
                shared.len() - 1
            });
            let part = &mut shared[i];
            match part.on.iter_mut().find(|(name, _)| name == job.name) {
                Some((_, count)) => *count += line.count,
                None => part.on.push((job.name.into(), line.count)),
            }
            part.count += line.count * job.each;
            part.buy += line.buy;
            part.usd = part.usd.zip(line.usd).map(|(a, b)| a + b);
        }
        orders.push(BoardOrder {
            name: job.name.into(),
            needed,
            boards: order.boards,
            assembled: order.assembly.as_ref().map_or(0, |a| a.boards),
            service: order.assembly.as_ref().map(|a| a.service.name()),
            work_usd: charges.iter().map(|c| c.usd).sum(),
            parts_usd,
        });
    }
    for part in shared.iter_mut().filter(|p| !p.by_assembler) {
        let line = priced(BomLine { source: part.source.clone(), count: part.count, ..Default::default() }, machines);
        (part.buy, part.usd) = (line.buy, line.usd);
    }
    shared.sort_by_key(|a| a.by_assembler);
    days.extend(shared.iter().filter(|p| p.usd.is_some()).filter_map(|p| p.source.as_of.clone()));
    let bought: f64 = shared.iter().filter(|p| !p.by_assembler).filter_map(|p| p.usd).sum();
    let usd = orders.iter().map(|o| o.work_usd + o.parts_usd).sum::<f64>() + bought;
    MachineCost { quantity: machines, orders, parts: shared, usd, as_of: days.into_iter().min().unwrap_or_else(|| AS_OF.into()) }
}

/// What a person buys for a machine that belongs to none of its boards.
#[derive(Clone, Debug, PartialEq)]
pub struct Bought {
    pub description: String,
    pub source: Sourcing,
    /// Pieces, or metres, for one machine.
    pub count: f64,
}

impl MachineCost {
    /// Adds what is bought for `what`, such as the cables. What a board takes as well becomes one line with it.
    pub fn add(&mut self, what: &str, bought: Vec<Bought>) {
        for b in bought {
            // Nobody sells a part of a metre.
            let count = b.count.ceil() as u32;
            let same = |p: &SharedPart| !p.by_assembler && p.source == b.source && p.description == b.description;
            let i = self.parts.iter().position(same).unwrap_or_else(|| {
                let (description, source) = (b.description.clone(), b.source.clone());
                self.parts.push(SharedPart { by_assembler: false, description, source, on: Vec::new(), count: 0, buy: 0, usd: Some(0.0) });
                self.parts.len() - 1
            });
            let part = &mut self.parts[i];
            part.on.push((what.into(), count));
            part.count += count;
            let line = priced(BomLine { source: part.source.clone(), count: part.count, ..Default::default() }, self.quantity);
            self.usd += line.usd.unwrap_or_default() - part.usd.unwrap_or_default();
            (part.buy, part.usd) = (line.buy, line.usd);
            if let Some(day) = b.source.as_of.filter(|day| part.usd.is_some() && *day < self.as_of) {
                self.as_of = day;
            }
        }
        // Lines that a person buys come first, as before.
        self.parts.sort_by_key(|p| p.by_assembler);
    }

    /// The parts of all boards as one table.
    pub fn parts_csv(&self) -> String {
        let head =
            ["Fitted by", "Description", "On", "Per machine", "Buy", "Total USD", "Price from", "Maker", "Maker part #", "LCSC part #"];
        let mut out = row(head);
        for p in &self.parts {
            let on: Vec<String> = p.on.iter().map(|(name, count)| format!("{count} x {name}")).collect();
            let s = &p.source;
            out += &row([
                if p.by_assembler { "assembler" } else { "you" },
                &p.description,
                &on.join(", "),
                &p.count.to_string(),
                &p.buy.to_string(),
                &p.usd.map_or(String::new(), number),
                s.as_of.as_deref().unwrap_or_default(),
                &s.maker,
                &s.mpn,
                s.lcsc.as_deref().unwrap_or_default(),
            ]);
        }
        out
    }

    /// Parts that the sum lacks, for no price is known.
    pub fn without_price(&self) -> impl Iterator<Item = &SharedPart> {
        self.parts.iter().filter(|p| p.usd.is_none())
    }
}
