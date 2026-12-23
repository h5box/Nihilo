//! What one device costs at a quantity. Prices and where they come from are in
//! docs/FAB.md under "Cost".

use crate::assembly::{designators, kinds};
use crate::gerber::number;
use crate::order::{Order, Service, finish};
use crate::purchase::{parts, screws};
use nihilo_ir::*;

/// The day of every price in this file.
pub const AS_OF: &str = "2026-12-23";

/// One position of the factory's bill.
pub struct Charge {
    pub what: &'static str,
    /// For the whole order.
    pub usd: f64,
    /// How it came about, for the whole order.
    pub basis: String,
}

/// `plastic_cm3`: volume of the printed parts of one device.
pub fn cost(d: &Design, l: &Layout, plastic_cm3: f64, devices: u32) -> CostReport {
    let order = Order::new(d, l, devices);
    let each = f64::from(order.devices);
    let mut charges = charges(&order);
    charges.extend(plastic(d, plastic_cm3, order.devices));
    for s in screws(d, order.devices) {
        let basis = format!("{} x {} a device, {} pieces at {}", s.count, s.source.mpn, s.buy, number(s.unit_usd.unwrap_or_default()));
        charges.push(Charge { what: "screws", usd: s.usd.unwrap_or_default(), basis });
    }
    let share = |c: Charge| CostItem { what: c.what.into(), usd: c.usd / each, basis: format!("{}; prices of {AS_OF}", c.basis) };
    let mut extras: Vec<CostItem> = charges.into_iter().map(share).collect();

    let lines: Vec<BomLine> = parts(&order).into_iter().map(|p| p.line).collect();
    let parts_usd = lines.iter().filter_map(|b| b.usd).sum::<f64>() / each;
    let unknown: Vec<&str> = lines.iter().filter(|b| b.usd.is_none()).map(|b| b.refdes[0].as_str()).collect();
    if !unknown.is_empty() {
        let basis = format!("the sum lacks these, because no price is known: {}", unknown.join(", "));
        extras.push(CostItem { what: "parts without a price".into(), usd: 0.0, basis });
    }
    let total_usd = parts_usd + extras.iter().map(|x| x.usd).sum::<f64>();
    let dates = lines.iter().filter(|b| b.usd.is_some()).filter_map(|b| b.source.as_of.clone());
    let as_of = dates.chain([AS_OF.to_string()]).min();
    CostReport { quantity: order.devices, lines, parts_usd, extras, total_usd, as_of }
}

/// What the factory asks for boards and work. The parts it fits come on top.
pub fn charges(o: &Order) -> Vec<Charge> {
    let mut out = vec![bare_boards(o.d, o.boards)];
    let Some(a) = &o.assembly else { return out };
    let mut add = |what, usd, basis| out.push(Charge { what, usd, basis });
    let standard = a.service == Service::Standard;
    let sides = a.sides.len() as f64;
    let boards = f64::from(a.boards);

    let (setup, stencil) = if standard { (25.56, 8.21) } else { (8.18, 1.53) };
    let each = if sides > 1.0 { "for each side " } else { "" };
    let basis = format!("{} service ({}), {each}{setup} + {stencil}", a.service.name(), a.why);
    add("set-up and stencil", sides * (setup + stencil), basis);

    // Parts with leads only are put in by hand and need no feeder.
    let on_reels: Vec<_> = kinds(o.d, &a.placed).into_iter().filter(|k| surface_pads(o.d, k.parts[0].id) > 0).collect();
    let count = on_reels.len();
    let dear: Vec<&str> = on_reels.iter().filter(|k| !k.parts[0].part.source.basic).map(|k| k.number).collect();
    if standard && count > 0 {
        add("feeders", 1.53 * count as f64, format!("{count} part numbers at 1.53"));
    } else if !dear.is_empty() {
        let basis = format!("{} of {count} part numbers are not Basic, 3.07 each: {}", dear.len(), dear.join(", "));
        add("feeders", 3.07 * dear.len() as f64, basis);
    }

    let per_board: usize = a.placed.iter().map(|p| surface_pads(o.d, p.id)).sum();
    if per_board > 0 {
        let joints = per_board as f64 * boards;
        let rate = match joints {
            j if standard && j > 100_000.0 => 0.0012,
            j if standard && j > 50_000.0 => 0.0013,
            _ => 0.0016,
        };
        let mut basis = format!("{per_board} joints on {} boards at {rate}", a.boards);
        let mut usd = joints * rate;
        if standard && usd < 0.48 * boards {
            usd = 0.48 * boards;
            basis += " would be less than the least charge, 0.48 a board";
        }
        add("surface joints", usd, basis);
    }

    let leads: Vec<_> = a.placed.iter().filter(|p| hole_pads(o.d, p.id) > 0).copied().collect();
    if !leads.is_empty() {
        let per_board: usize = leads.iter().map(|p| hole_pads(o.d, p.id)).sum();
        let joints = per_board as f64 * boards;
        let rate = match joints {
            j if j > 30_000.0 => 0.012,
            j if j > 10_000.0 => 0.015,
            _ => 0.0164,
        };
        let basis = format!("{per_board} joints on {} boards at {rate}, and 3.58 once: {}", a.boards, designators(&leads, ", "));
        add("joints by hand", joints * rate + 3.58, basis);
    }

    if standard {
        add("packing", 0.50, "once; the factory does not say whether it means every board".into());
    }
    let cm2 = o.d.board.width_mm * o.d.board.height_mm / 100.0;
    if cm2 > 650.0 {
        add("large board", 57.46, format!("{cm2:.0} cm2 are more than 650"));
    }
    add("placement check", 0.45, "option Confirm Parts Placement, once".into());
    out
}

/// Holders for boards that a machine cannot grip. No price is known beyond 199.
pub fn holder_usd(boards: u32) -> f64 {
    match boards {
        ..30 => 16.42,
        30..100 => 24.63,
        _ => 41.04,
    }
}

/// An X-ray picture of a part whose joints nobody can see.
pub fn x_ray_usd(pictures: u32) -> f64 {
    let each = match pictures {
        ..=10 => 1.64,
        11..=50 => 0.82,
        51..=200 => 0.49,
        _ => 0.33,
    };
    each * f64::from(pictures)
}

/// Pads soldered with paste, on a part that a machine puts down.
fn surface_pads(d: &Design, part: PartId) -> usize {
    d.footprint(part).pads.iter().filter(|p| p.kind == PadKind::Smd).count()
}

/// Leads in plated holes. The tabs of a socket count, even if its contacts lie on
/// the surface.
fn hole_pads(d: &Design, part: PartId) -> usize {
    d.footprint(part).pads.iter().filter(|p| p.kind == PadKind::Tht).count()
}

/// Asked for 100 x 100 mm in these numbers.
const QUOTED: [f64; 4] = [5.0, 10.0, 30.0, 100.0];

/// Two layers of copper on FR4. Between the quotes everything is taken as linear.
fn bare_boards(d: &Design, count: u32) -> Charge {
    let b = &d.board;
    let n = f64::from(count);
    // In units of the board that was quoted.
    let size = b.width_mm * b.height_mm / 1e4;
    let coat = match b.finish {
        Finish::LeadedHasl => 0.0,
        Finish::Hasl => between([1.3, 1.6, 2.5, 10.0], n),
        Finish::Enig => between([17.7, 18.9, 23.5, 39.7], n),
    };
    // It depends on the area as well, but for smaller boards nobody has asked.
    let coat = coat * size.max(1.0) * (n / 100.0).max(1.0);
    let what = format!("{count} boards of {} x {} mm", number(b.width_mm), number(b.height_mm));
    let small = b.width_mm <= 100.0 && b.height_mm <= 100.0;
    let (usd, mut basis) = if small && count <= 10 {
        let offer = if count <= 5 { 2.0 } else { 5.0 };
        (offer + coat, format!("{what}: {offer:.2} special offer, {coat:.2} for {}", finish(b.finish)))
    } else {
        let engineering = between([4.0, 4.0, 4.0, 8.0], n);
        let area = n * size * between([0.9633, 0.9633, 0.9633, 0.746], n);
        let film = n * size * between([0.0, 0.0, 0.0, 0.028], n);
        let basis = format!("{what}: {engineering:.2} engineering, {area:.2} area, {film:.2} film, {coat:.2} for {}", finish(b.finish));
        (engineering + area + film + coat, basis + ", after quotes for 30 and 100 boards of 100 x 100 mm")
    };
    let unlike = unlike_quoted(b);
    if !unlike.is_empty() {
        basis += &format!("; no price is known for {}, which may cost more", unlike.join(", "));
    }
    Charge { what: "bare boards", usd, basis }
}

/// What a board has that the quoted ones had not.
pub fn unlike_quoted(b: &BoardSpec) -> Vec<String> {
    let mut out = Vec::new();
    if b.color != "green" {
        out.push(format!("{} mask", b.color));
    }
    if (b.thickness_mm - 1.6).abs() > 1e-6 {
        out.push(format!("a thickness of {} mm", number(b.thickness_mm)));
    }
    if (b.copper_um - 35.0).abs() > 1e-6 {
        out.push(format!("copper of {} um", number(b.copper_um)));
    }
    if b.rules.via_drill_mm < 0.3 - 1e-6 || b.rules.via_mm < 0.45 - 1e-6 {
        out.push(format!("vias of {} mm with a hole of {} mm", number(b.rules.via_mm), number(b.rules.via_drill_mm)));
    }
    out
}

/// The value at `n` boards of something known for the numbers in [`QUOTED`]; beyond
/// them, what it is at the nearest.
fn between(known: [f64; 4], n: f64) -> f64 {
    let Some(i) = QUOTED.iter().position(|q| *q >= n) else { return known[3] };
    if i == 0 {
        return known[0];
    }
    let t = (n - QUOTED[i - 1]) / (QUOTED[i] - QUOTED[i - 1]);
    known[i - 1] + t * (known[i] - known[i - 1])
}

/// Filament: grams per cubic centimetre, and dollars per kilogram for the MH Build
/// series of matterhackers.com.
const FILAMENTS: [(&str, f64, f64); 4] = [("PLA", 1.24, 19.99), ("PETG", 1.27, 20.99), ("ABS", 1.04, 19.99), ("ASA", 1.07, 29.99)];

fn plastic(d: &Design, cm3: f64, devices: u32) -> Option<Charge> {
    let asked = d.enclosure.as_ref().map(|e| e.material.as_str()).filter(|_| cm3 > 0.0)?;
    let known = FILAMENTS.iter().find(|f| f.0.eq_ignore_ascii_case(asked));
    let (name, density, per_kg) = *known.unwrap_or(&FILAMENTS[0]);
    let grams = cm3 * density;
    let mut basis = format!("{cm3:.1} cm3 of {name}, printed solid: {grams:.0} g a device at {per_kg} per kg, without the work");
    if known.is_none() {
        basis += &format!("; no price is known for {asked}");
    }
    Some(Charge { what: "printed plastic", usd: f64::from(devices) * grams * per_kg / 1e3, basis })
}
