//! What one device costs at a quantity. Prices and where they come from are in
//! docs/FAB.md under "Cost".

use crate::assembly::{designators, kinds};
use crate::bodies::{Bodies, OwnSolid};
use crate::gerber::number;
use crate::order::{Both, Order, Service, both, colour_zh, finish};
use crate::purchase::{door_screws, feet, magnets, parts, screws, shaft_magnets};
use nihilo_ir::*;

/// Names the item that tells what is not in the sum, because nobody has to buy it.
pub const OWNED: &str = "parts that are there already";

/// The day of every price in this file.
pub const AS_OF: &str = "2026-12-23";

/// One position of the factory's bill.
pub struct Charge {
    pub what: &'static str,
    /// For the whole order.
    pub usd: f64,
    /// How it came about, for the whole order.
    pub basis: Both,
    /// The day of the price, if it is not [`AS_OF`].
    pub as_of: Option<&'static str>,
}

pub fn cost(d: &Design, l: &Layout, bodies: &Bodies, devices: u32) -> CostReport {
    let order = Order::new(d, l, devices);
    let each = f64::from(order.devices);
    let mut charges = work(&order, bodies);
    let doors = door_screws(d, order.devices, None).into_iter().map(|s| ("screws of the doors", s));
    for (what, s) in screws(d, order.devices, None).into_iter().map(|s| ("screws", s)).chain(doors) {
        let (count, mpn, buy, usd) = (s.count, &s.source.mpn, s.buy, number(s.unit_usd.unwrap_or_default()));
        let basis =
            both(format!("{count} x {mpn} a device, {buy} pieces at {usd}"), format!("每台 {count} 个 {mpn}，共买 {buy} 个，每个 {usd}"));
        charges.push(Charge { what, usd: s.usd.unwrap_or_default(), basis, as_of: None });
    }
    let item = |what: &str, usd: f64, basis: Both| CostItem { what: what.into(), usd, basis: basis.en, basis_zh: basis.zh };
    let dated = |day: &str| both(format!("; prices of {day}"), format!("；{day} 的价格"));
    let share = |c: Charge| item(c.what, c.usd / each, c.basis.then(dated(c.as_of.unwrap_or(AS_OF))));
    let oldest = charges.iter().map(|c| c.as_of.unwrap_or(AS_OF)).min().unwrap_or(AS_OF).to_string();
    let mut extras: Vec<CostItem> = charges.into_iter().map(share).collect();

    let lines: Vec<BomLine> = parts(&order).into_iter().map(|p| p.line).collect();
    let parts_usd = lines.iter().filter_map(|b| b.usd).sum::<f64>() / each;
    let unknown: Vec<&str> = lines.iter().filter(|b| b.usd.is_none()).map(|b| b.refdes[0].as_str()).collect();
    let magnets = magnets(d, order.devices).into_iter().chain(shaft_magnets(d, order.devices));
    let magnets = magnets.map(|b| format!("{} x magnet {}", b.count, b.source.mpn));
    let feet = feet(d, order.devices).into_iter().map(|b| format!("{} x rubber foot {}", b.count, b.source.mpn));
    let magnets: Vec<String> = magnets.chain(feet).collect();
    let unknown: Vec<&str> = unknown.into_iter().chain(magnets.iter().map(String::as_str)).collect();
    if !unknown.is_empty() {
        let names = unknown.join(", ");
        let basis = both(format!("the sum lacks these, because no price is known: {names}"), format!("查不到价格，没有算进总价：{names}"));
        extras.push(item("parts without a price", 0.0, basis));
    }
    let owned: Vec<&BomLine> = lines.iter().filter(|b| b.source.owned).collect();
    if !owned.is_empty() {
        let names = owned.iter().flat_map(|b| &b.refdes).map(String::as_str).collect::<Vec<_>>().join(", ");
        let worth: Option<f64> = owned.iter().map(|b| b.unit_usd.map(|u| u * f64::from(b.count))).sum();
        let (en, zh) = match worth {
            Some(usd) => (format!("worth {usd:.2} USD a device"), format!("每台值 {usd:.2} USD")),
            None => ("of unknown worth".into(), "不知道值多少".into()),
        };
        let basis = both(format!("not in the sum, {en}: {names}"), format!("没有算进总价，{zh}：{names}"));
        extras.push(item(OWNED, 0.0, basis));
    }
    let total_usd = parts_usd + extras.iter().map(|x| x.usd).sum::<f64>();
    let dates = lines.iter().filter(|b| b.usd.is_some()).filter_map(|b| b.source.as_of.clone());
    let as_of = dates.chain([oldest]).min();
    CostReport { quantity: order.devices, lines, parts_usd, extras, total_usd, judged: None, as_of }
}

/// What an order pays in the Economic service for each product that is not on the assembly line. The Standard one takes half of that for every product.
pub const FEEDER_USD: f64 = 3.07;

/// "When both Economic PCBA and Standard PCBA are available for the same order, the total price difference between the two options must be at least
/// $14.93. If the difference is less than $14.93, the shortfall is charged as a handling fee."
/// (https://jlcpcb.com/help/article/pcb-assembly-price, read on 2027-01-02.) No order of ours has it in its bill: we take the Standard service only
/// where there is no other, and of that the page names no fee.
pub const APART_USD: f64 = 14.93;

/// Whether an order with this part pays for a feeder, on any board that does not need the Standard service.
pub fn needs_feeder(def: &PartDef, source: &Sourcing) -> bool {
    let fitted = !source.by_hand && source.lcsc.is_some() && source.cpl.is_some() && def.on_board();
    fitted && !source.basic && def.footprints.iter().any(|f| f.pads.iter().any(|p| p.kind == PadKind::Smd))
}

/// The feeders of an order as far as they can be known before a board is laid out: every part on one side.
pub fn feeders(d: &Design) -> Option<Charge> {
    let at = |(part, _)| Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    let l = Layout { placements: d.real_parts().map(at).collect(), ..Layout::default() };
    charges(&Order::new(d, &l, d.limits.quantity)).into_iter().find(|c| c.what == "feeders")
}

/// Everything but parts and screws: what the factory asks, and the printed plastic.
pub fn work(o: &Order, bodies: &Bodies) -> Vec<Charge> {
    let mut out = charges(o);
    out.extend(plastic(o.d, bodies.case_cm3, o.devices));
    out.extend(solids(&bodies.solids, o.devices));
    out
}

/// What the factory asks for boards and work. The parts it fits come on top.
pub fn charges(o: &Order) -> Vec<Charge> {
    let mut out = vec![bare_boards(o.d, o.boards)];
    let Some(a) = &o.assembly else { return out };
    let mut add = |what, usd, basis| out.push(Charge { what, usd, basis, as_of: None });
    let standard = a.service == Service::Standard;
    let sides = a.sides.len() as f64;
    let boards = f64::from(a.boards);

    let (setup, stencil) = if standard { (25.56, 8.21) } else { (8.18, 1.53) };
    let each = if sides > 1.0 { both("for each side ", "每面 ") } else { both("", "") };
    let en = format!("{} service ({}), {}{setup} + {stencil}", a.service.name(), a.why.en, each.en);
    let zh = format!("{}服务（{}），{}{setup} + {stencil}", if standard { "标准型" } else { "经济型" }, a.why.zh, each.zh);
    add("set-up and stencil", sides * (setup + stencil), both(en, zh));

    // Parts with leads only are put in by hand.
    let on_reels: Vec<_> = kinds(o.d, &a.placed).into_iter().filter(|k| surface_pads(o.d, k.parts[0].id) > 0).collect();
    let count = on_reels.len();
    let dear: Vec<&str> = on_reels.iter().filter(|k| !k.parts[0].part.source.basic).map(|k| k.number).collect();
    if standard && count > 0 {
        add("feeders", 1.53 * count as f64, both(format!("{count} part numbers at 1.53"), format!("{count} 种元件，每种 1.53")));
    } else if !dear.is_empty() {
        let (n, names) = (dear.len(), dear.join(", "));
        let basis = both(
            format!("{n} of {count} part numbers are not Basic, {FEEDER_USD} each: {names}"),
            format!("{count} 种元件里有 {n} 种不属于基础库，每种 {FEEDER_USD}：{names}"),
        );
        add("feeders", FEEDER_USD * n as f64, basis);
    }

    let per_board: usize = a.placed.iter().map(|p| surface_pads(o.d, p.id)).sum();
    if per_board > 0 {
        let joints = per_board as f64 * boards;
        let rate = match joints {
            j if standard && j > 100_000.0 => 0.0012,
            j if standard && j > 50_000.0 => 0.0013,
            _ => 0.0016,
        };
        let n = a.boards;
        let mut basis =
            both(format!("{per_board} joints on {n} boards at {rate}"), format!("每块板 {per_board} 个焊点，共 {n} 块，每点 {rate}"));
        let mut usd = joints * rate;
        if standard && usd < 0.48 * boards {
            usd = 0.48 * boards;
            basis = basis.then(both(" would be less than the least charge, 0.48 a board", "，不到最低收费，按每块 0.48 计"));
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
        let (n, names) = (a.boards, designators(&leads, ", "));
        let basis = both(
            format!("{per_board} joints on {n} boards at {rate}, and 3.58 once: {names}"),
            format!("每块板 {per_board} 个焊点，共 {n} 块，每点 {rate}，另加一次 3.58：{names}"),
        );
        add("joints by hand", joints * rate + 3.58, basis);
    }

    if standard {
        let basis = both("once; the factory does not say whether it means every board", "只算一次；工厂没有说明是否每块板都收");
        add("packing", 0.50, basis);
    }
    let cm2 = o.d.board.width_mm * o.d.board.height_mm / 100.0;
    if cm2 > 650.0 {
        add("large board", 57.46, both(format!("{cm2:.0} cm2 are more than 650"), format!("{cm2:.0} cm2，超过了 650")));
    }
    add("placement check", 0.45, both("option Confirm Parts Placement, once", "选项 Confirm Parts Placement（确认元件摆放），只收一次"));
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

/// What is published about boards of more than two layers: far less than the quotes for two.
struct Pressed {
    /// "From" so much for 5 boards up to 100 x 100 mm.
    few: f64,
    /// For a board of 100 x 100 mm when there are 100 of them.
    many: f64,
    many_as_of: &'static str,
    source: Both,
}

fn pressed(layers: u8) -> Pressed {
    match layers {
        // https://jlcpcb.com/blog/special-discount-on-quality-4-layers-pcbs
        ..=4 => Pressed {
            few: 7.0,
            many: 1.063,
            many_as_of: "2024-03",
            source: both("the factory's price for 100 boards of 100 x 100 mm in 2024-03", "工厂 2024-03 对 100 块 100 x 100 mm 的价格"),
        },
        // https://atlaspcb.com/blog/jlcpcb-vs-custom-pcb-manufacturer-production-volume-cost-2026
        // says 670 to 950 for 100 boards of 100 x 80 mm; this is the middle.
        _ => Pressed {
            few: 35.0,
            many: 10.13,
            many_as_of: AS_OF,
            source: both("what a competitor says about 100 boards of 100 x 80 mm", "另一家工厂对 100 块 100 x 80 mm 的估计"),
        },
    }
}

/// Boards of four and six layers. Fewer pieces share the same work, so the price for one is
/// taken to rise as it does with two layers. An estimate, and called one.
fn pressed_boards(b: &BoardSpec, count: u32) -> Charge {
    let n = f64::from(count);
    let (known, size) = (pressed(b.layers), b.width_mm * b.height_mm / 1e4);
    let size_mm = format!("{} x {} mm", number(b.width_mm), number(b.height_mm));
    let layers = b.layers;
    let (what, zh) = (format!("{count} boards of {size_mm} with {layers} layers"), format!("{count} 块 {size_mm} 的 {layers} 层板"));
    let small = b.width_mm <= 100.0 && b.height_mm <= 100.0;
    let (usd, mut basis, as_of) = if small && count <= 5 {
        let basis =
            both(format!("{what}: {:.2}, the least the factory names", known.few), format!("{zh}：{:.2}，工厂公布的起价", known.few));
        (known.few, basis, None)
    } else {
        // Of two layers, without the finish, in the same number and size.
        let plain = |n: f64, size: f64| between([4.0, 4.0, 4.0, 8.0], n) + n * size * between([0.9633, 0.9633, 0.9633, 0.774], n);
        let usd = (100.0 * known.many * plain(n, size) / plain(100.0, 1.0)).max(known.few);
        let Both { en, zh: from } = known.source;
        let basis = both(
            format!("{what}: {usd:.2}, an estimate from {en}, for other numbers and sizes in proportion to boards with two layers"),
            format!("{zh}：{usd:.2}，估计值，依据是{from}，其他数量和尺寸按双层板的比例推算"),
        );
        (usd, basis, Some(known.many_as_of))
    };
    let mut unlike = unlike_quoted(b);
    if b.finish == Finish::Enig && layers < 6 {
        unlike.push(both("a finish of gold", "沉金"));
    }
    if !b.is_usual_build() {
        let name = b.pressed().map_or("", |s| s.name);
        unlike.push(both(format!("the build {name}"), format!("叠层 {name}")));
    }
    basis = with_unknown(basis, unlike);
    Charge { what: "bare boards", usd, basis, as_of }
}

/// Names what may cost more than what was calculated.
fn with_unknown(basis: Both, unlike: Vec<Both>) -> Both {
    if unlike.is_empty() {
        return basis;
    }
    let (en, zh): (Vec<String>, Vec<String>) = unlike.into_iter().map(|x| (x.en, x.zh)).unzip();
    let (en, zh) = (en.join(", "), zh.join("、"));
    basis.then(both(format!("; no price is known for {en}, which may cost more"), format!("；{zh}没有查到价格，可能更贵")))
}

/// On FR4. Between the quotes for two layers everything is taken as linear.
fn bare_boards(d: &Design, count: u32) -> Charge {
    let b = &d.board;
    if b.layers > 2 {
        return pressed_boards(b, count);
    }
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
    let size_mm = format!("{} x {} mm", number(b.width_mm), number(b.height_mm));
    let (what, zh) = (format!("{count} boards of {size_mm}"), format!("{count} 块 {size_mm} 的板"));
    let Both { en: finish, zh: finish_zh } = finish(b.finish);
    let small = b.width_mm <= 100.0 && b.height_mm <= 100.0;
    let (usd, basis) = if small && count <= 10 {
        let offer = if count <= 5 { 2.0 } else { 5.0 };
        let basis = both(
            format!("{what}: {offer:.2} special offer, {coat:.2} for {finish}"),
            format!("{zh}：特价 {offer:.2}，{finish_zh} {coat:.2}"),
        );
        (offer + coat, basis)
    } else {
        let engineering = between([4.0, 4.0, 4.0, 8.0], n);
        let area = n * size * between([0.9633, 0.9633, 0.9633, 0.746], n);
        let film = n * size * between([0.0, 0.0, 0.0, 0.028], n);
        let en = format!("{what}: {engineering:.2} engineering, {area:.2} area, {film:.2} film, {coat:.2} for {finish}");
        let zh = format!("{zh}：工程费 {engineering:.2}，板费 {area:.2}，菲林 {film:.2}，{finish_zh} {coat:.2}");
        let from = both(", after quotes for 30 and 100 boards of 100 x 100 mm", "；按 100 x 100 mm 的板 30 块和 100 块的报价推算");
        (engineering + area + film + coat, both(en, zh).then(from))
    };
    Charge { what: "bare boards", usd, basis: with_unknown(basis, unlike_quoted(b)), as_of: None }
}

/// Note 3 of https://jlcpcb.com/capabilities/pcb-capabilities, read on 2026-12-25, the same for any number of layers: "0.1mm or
/// 0.15mm hole size with any size via diameter, and 0.2mm or 0.25mm hole size with via diameter less than 0.45mm, will cost more."
pub fn vias_cost_more(b: &BoardSpec) -> bool {
    let (hole, pad) = (b.rules.via_drill_mm, b.rules.via_mm);
    hole < 0.2 - 1e-6 || hole < 0.3 - 1e-6 && pad < 0.45 - 1e-6
}

/// What a board has that the quoted ones had not.
pub fn unlike_quoted(b: &BoardSpec) -> Vec<Both> {
    let mut out = Vec::new();
    if b.color != "green" {
        out.push(both(format!("{} mask", b.color), format!("{}阻焊", colour_zh(&b.color))));
    }
    if (b.thickness_mm - 1.6).abs() > 1e-6 {
        let mm = number(b.thickness_mm);
        out.push(both(format!("a thickness of {mm} mm"), format!("{mm} mm 板厚")));
    }
    if (b.copper_um - 35.0).abs() > 1e-6 {
        let um = number(b.copper_um);
        out.push(both(format!("copper of {um} um"), format!("{um} um 铜厚")));
    }
    if vias_cost_more(b) {
        let (via, hole) = (number(b.rules.via_mm), number(b.rules.via_drill_mm));
        out.push(both(format!("vias of {via} mm with a hole of {hole} mm"), format!("{via} mm 过孔（孔径 {hole} mm）")));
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

/// The material of printed solids, one position for each plastic, and what no price is known for.
fn solids(all: &[OwnSolid], devices: u32) -> Vec<Charge> {
    let name = |b: &OwnSolid| if b.count == 1 { b.name.clone() } else { format!("{} x {}", b.count, b.name) };
    let priced = |b: &OwnSolid| if b.printed { Plastic::named(&b.material) } else { None };
    let mut out = Vec::new();
    for Plastic { name: plastic, density, usd_per_kg, .. } in PLASTICS {
        let of: Vec<&OwnSolid> = all.iter().filter(|b| priced(b).is_some_and(|p| p.name == plastic)).collect();
        if of.is_empty() {
            continue;
        }
        let cm3: f64 = of.iter().map(|b| f64::from(b.count) * b.cm3).sum();
        let (grams, names) = (cm3 * density, of.iter().map(|b| name(b)).collect::<Vec<_>>().join(", "));
        let basis = both(
            format!("{names}: {cm3:.1} cm3 of {plastic}, printed solid: {grams:.0} g a device at {usd_per_kg} per kg, without the work"),
            format!("{names}：{cm3:.1} cm3 的 {plastic}，按实心算：每台 {grams:.0} g，每公斤 {usd_per_kg}，不含打印的人工"),
        );
        out.push(Charge { what: "printed solids", usd: f64::from(devices) * grams * usd_per_kg / 1e3, basis, as_of: None });
    }
    let others: Vec<String> = all.iter().filter(|b| priced(b).is_none()).map(|b| format!("{} ({})", name(b), b.how)).collect();
    if !others.is_empty() {
        let names = others.join(", ");
        let basis = both(format!("the sum lacks these, because no price is known: {names}"), format!("查不到价格，没有算进总价：{names}"));
        out.push(Charge { what: "solids without a price", usd: 0.0, basis, as_of: None });
    }
    out
}

fn plastic(d: &Design, cm3: f64, devices: u32) -> Option<Charge> {
    let asked = d.enclosure.as_ref().map(|e| e.material.as_str()).filter(|_| cm3 > 0.0)?;
    let known = Plastic::named(asked);
    let Plastic { name, density, usd_per_kg: per_kg, .. } = known.unwrap_or(PLASTICS[0]);
    let grams = cm3 * density;
    let mut basis = both(
        format!("{cm3:.1} cm3 of {name}, printed solid: {grams:.0} g a device at {per_kg} per kg, without the work"),
        format!("{cm3:.1} cm3 的 {name}，按实心算：每台 {grams:.0} g，每公斤 {per_kg}，不含打印的人工"),
    );
    if known.is_none() {
        basis = basis.then(both(format!("; no price is known for {asked}"), format!("；没有查到 {asked} 的价格")));
    }
    Some(Charge { what: "printed plastic", usd: f64::from(devices) * grams * per_kg / 1e3, basis, as_of: None })
}
