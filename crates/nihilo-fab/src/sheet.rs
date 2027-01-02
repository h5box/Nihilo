//! `order.md`: for somebody who orders a board for the first time.
//!
//! How the pages of the factory follow each other and what they ask was read on
//! 2026-12-23; docs/FAB.md has the sources.

use crate::assembly::{Placed, comment, designators, kinds};
use crate::bodies::{Bodies, OwnSolid};
use crate::cost::{APART_USD, AS_OF, charges, holder_usd, unlike_quoted, vias_cost_more, x_ray_usd};
use crate::gerber::number;
use crate::layout::unnamed;
use crate::markdown::Page;
use crate::order::{Assembly, Order, STANDARD_MM, Service};
use crate::purchase::{door_screws, feet, magnets, owner, parts, screws, shaft_magnets};
use nihilo_geom::copper::{Origin, holes};
use nihilo_geom::surface::{Opening, dots_over_vias, openings, text_face};
use nihilo_geom::{Rect, Shape, place};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// What else is in the package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beside {
    /// Length of the screws that close the enclosure.
    pub screw_mm: Option<f64>,
    /// Of those that hold its doors.
    pub door_mm: Option<f64>,
    /// `test/jig.md` tells about the jig.
    pub jig: bool,
    /// Why there is no jig although the test needs one: what would help, and what is in the way.
    pub no_jig: Vec<String>,
    /// The printed parts of the enclosure, by the names of their files in `mechanics/`.
    pub case: Vec<String>,
    /// They lie in `mechanics/solids/`.
    pub solids: Vec<OwnSolid>,
    /// The test of finished boards is still worked out, and `test/` is not there.
    pub untested: bool,
    /// What the test does not find, the most of it first, and what a person can do about it.
    pub unfound: Vec<String>,
    /// What the heat was judged by besides the board itself: air that somebody has to make.
    pub air: Vec<String>,
    /// Faults of single parts of which nobody can say what they do.
    pub untried: Vec<String>,
}

/// `order.md`: what to upload, what to choose, what to look at before paying.
pub fn order_sheet(d: &Design, l: &Layout, devices: u32) -> String {
    order_sheet_with(d, l, devices, &Beside::default())
}

/// Narrower webs of solder mask are only made when the order says so.
const PLAIN_WEB_MM: f64 = 0.2;
/// The factory contradicts itself about plated slots between 0.5 mm and this.
const PLAIN_SLOT_MM: f64 = 0.65;
/// Nobody can measure less.
const HAIR_MM: f64 = 5e-4;

struct Sheet<'a> {
    d: &'a Design,
    l: &'a Layout,
    o: Order<'a>,
    file: String,
    beside: Beside,
}

/// Over what a source tells with `note`.
pub const NOTES: &str = "What the designer says";

/// The same with what is known only where the whole package is made.
pub fn order_sheet_with(d: &Design, l: &Layout, devices: u32, beside: &Beside) -> String {
    let s = Sheet { d, l, o: Order::new(d, l, devices), file: crate::file_name(d), beside: beside.clone() };
    let mut p = Page::default();
    s.head(&mut p);
    if !beside.air.is_empty() {
        p.title(2, "It needs its wind");
        p.list(beside.air.iter().cloned());
    }
    if !d.says.is_empty() {
        p.title(2, NOTES);
        p.list(d.says.iter().cloned());
    }
    let mut count = 0;
    let mut step = |title: &str, p: &mut Page| {
        count += 1;
        p.title(2, &format!("{count}. {title}"));
    };
    step("Upload the board", &mut p);
    s.upload(&mut p);
    step("Choose the board", &mut p);
    s.board(&mut p);
    if let Some(a) = &s.o.assembly {
        step("Switch on the assembly", &mut p);
        s.assembly(a, &mut p);
        step("Upload the two lists", &mut p);
        s.lists(&mut p);
        step("Compare the parts", &mut p);
        s.parts(a, &mut p);
        step("Compare the placement", &mut p);
        s.placement(a, &mut p);
    }
    step("Compare the price", &mut p);
    s.price(&mut p);
    step("Pay", &mut p);
    p.say(
        "Say what kind of product it is, save it to the cart, open the checkout, give address and way of shipping, and pay. \
         An order cannot be cancelled once the boards are being made.",
    );
    if s.o.assembly.is_some() {
        step("Confirm the placement", &mut p);
        p.say(
            "Read your mail during the next days. The factory sends you the final placement and waits until you confirm it; it \
             may also have questions. Compare the placement with the tables above once more: this time it is the one the \
             machines work from.",
        );
    }
    step("When the boards arrive", &mut p);
    s.arrival(&mut p);
    s.by_hand(&mut p);
    s.soldered_leads(&mut p);
    s.loose(&mut p);
    s.solids(&mut p);
    s.unverified(&mut p);
    s.untried(&mut p);
    p.text()
}

fn bears(who: &[&str]) -> String {
    format!("{} {}", who.join(", "), if who.len() == 1 { "bears" } else { "bear" })
}

impl<'a> Sheet<'a> {
    fn head(&self, p: &mut Page) {
        let (d, o, own) = (self.d, &self.o, self.own_parts());
        let title = if d.name.is_empty() { "this board".into() } else { format!("{} {}", d.name, d.version) };
        p.title(1, &format!("How to order {title}"));
        let what = match (&o.assembly, own.is_empty()) {
            (Some(_), _) => "finished boards at JLCPCB (jlcpcb.com): the factory makes the boards and puts the parts on",
            (None, false) => "bare boards at JLCPCB (jlcpcb.com). You buy and solder all parts yourself",
            (None, true) => "bare boards at JLCPCB (jlcpcb.com). No parts belong on them",
        };
        p.say(format!(
            "This sheet orders {what}. Take the steps in turn. Nothing is bought before the step *Pay*. Rules and prices are those \
             of {AS_OF}. The page may call a field a little differently; go by the meaning then."
        ));
        if o.devices > 5 {
            let few = crate::cost::cost(d, self.l, &Bodies::default(), 5);
            let left_out = [
                (few.lines.iter().any(|b| b.usd.is_none()), "parts whose price nobody knows, "),
                (d.enclosure.is_some(), "the printed enclosure, "),
                (!self.beside.solids.is_empty(), "the solids, "),
            ];
            let left_out: String = left_out.iter().filter(|x| x.0).map(|x| x.1).collect();
            // A limit of the cost that is meant for all of them would refuse five.
            let limit = d.limits.cost_usd.filter(|_| d.limits.cost_pieces.is_none());
            let limit = limit.map(|usd| format!(" and `cost {usd}USD from {}`", o.devices)).unwrap_or_default();
            p.say(format!(
                "**Has nobody held a board of this version in hands yet? Then order 5 first.** Write `quantity 5`{limit} into `limits` of the \
                 source, run `nihilo fab` again and use the new sheet. A mistake costs 5 boards then, not {}. The 5 come to about \
                 {:.0} USD together, without {left_out}shipping and taxes.",
                o.boards,
                5.0 * few.total_usd
            ));
        }
        let b = &d.board;
        let mut rows = vec![[
            "boards".into(),
            format!("{} of {} x {} mm, for {}", o.boards, number(b.width_mm), number(b.height_mm), many(o.devices, "device")),
        ]];
        if let Some(a) = &o.assembly {
            let side = if let [one] = a.sides[..] { format!("the {}", side_name(one)) } else { "both sides".into() };
            let kinds = kinds(d, &a.placed).len();
            rows.push(["parts".into(), format!("{} on each board, of {kinds} kinds, on {side}", a.placed.len())]);
            rows.push(["service".into(), format!("{} ({})", a.service.name(), a.why.en)]);
        }
        if !own.is_empty() {
            let own: Vec<&str> = own.iter().map(|(id, _)| d.parts[*id].refdes.as_str()).collect();
            rows.push(["left to you".into(), format!("{}, see [below](#what-you-buy-and-solder-yourself)", own.join(", "))]);
        }
        let more: Vec<&str> = self.beside.case.iter().chain(self.beside.solids.iter().map(|b| &b.name)).map(String::as_str).collect();
        let without = if more.is_empty() { "" } else { "what goes around the board, " };
        if !more.is_empty() {
            rows.push(["around the board".into(), format!("{}, see [below](#what-else-belongs-to-it)", more.join(", "))]);
        }
        rows.push(["bill".into(), format!("{}, without {without}shipping, customs and taxes", self.whole_bill())]);
        p.table(["in short", ""], rows);
    }

    fn upload(&self, p: &mut Page) {
        let b = &self.d.board;
        p.say(format!(
            "Open <https://cart.jlcpcb.com/quote>, sign in, and add the file `electronics/{}-gerber.zip` as it is. The page reads \
             layers and size from it and must come to **{} layers** and **{} x {} mm**. Then open the viewer on the page and compare:",
            self.file,
            b.layers,
            number(b.width_mm),
            number(b.height_mm)
        ));
        let mut rows: Vec<[String; 2]> = Vec::new();
        if b.layers > 2 {
            let order = b.coppers().map(|c| match b.face(c) {
                Some(Face::Top) => "`.GTL`".to_string(),
                Some(Face::Bottom) => "`.GBL`".into(),
                None => format!("`.G{}`", c.index()),
            });
            rows.push(["order of the copper".into(), format!("{}, from the top down", order.collect::<Vec<_>>().join(", "))]);
        }
        for side in Face::ALL {
            let mut words: Vec<String> = Vec::new();
            for text in b.texts.iter().filter(|t| text_face(self.d, self.l, t) == side) {
                let word = format!("\"{}\"", text.text);
                if !words.contains(&word) {
                    words.push(word);
                }
            }
            if !words.is_empty() {
                rows.push([side_name(side).into(), format!("the words {} can be read, they are not mirrored", words.join(", "))]);
            }
            let bare = self
                .d
                .real_parts()
                .filter(|(id, _)| self.d.def(*id).class == PartClass::TestPoint && self.l.placement(*id).is_some_and(|p| p.face == side));
            let mut bare: Vec<&str> = bare.map(|(_, p)| p.refdes.as_str()).collect();
            bare.sort_by_key(|r| natural(r));
            if !bare.is_empty() {
                rows.push([side_name(side).into(), format!("the test points {} are blank metal, not covered", bare.join(", "))]);
            }
            let spots = self.l.spots.iter().filter(|s| s.face == side).count();
            if spots > 0 {
                rows.push([
                    side_name(side).into(),
                    format!("round spots of blank metal without a part, for the contacts of the test: {spots}"),
                ]);
            }
        }
        let mut wide: BTreeMap<String, usize> = BTreeMap::new();
        for h in &b.holes {
            *wide.entry(number(h.drill_mm)).or_default() += 1;
        }
        rows.extend(wide.into_iter().map(|(mm, n)| ["holes for screws".into(), format!("{n} of {mm} mm")]));
        let slots = self.slots(|_, _| true);
        if !slots.is_empty() {
            rows.push(["slots".into(), slots.iter().map(|(refdes, n)| format!("{n} at {refdes}")).collect::<Vec<_>>().join(", ")]);
        }
        let corners = match b.corner_mm {
            _ if !b.outline.is_empty() => format!("{} corners", b.outline.len()),
            r if b.width_mm == b.height_mm && 2.0 * r >= b.width_mm => format!("a circle of {} mm", number(b.width_mm)),
            r if r > 0.0 => format!("corners rounded with {} mm", number(r)),
            _ => "square corners".into(),
        };
        let line = match b.cutouts.len() {
            0 => format!("one closed line, {corners}"),
            n => format!("one closed line around the board, {corners}, and {n} inside, where pieces are cut out"),
        };
        rows.push(["outline".into(), line]);
        p.table(["where", "what to see"], rows);
    }

    /// Parts with slots of a kind, and how many each has.
    fn slots(&self, wanted: impl Fn(PadKind, f64) -> bool) -> Vec<(&'a str, usize)> {
        let one = |p: &Placement| {
            let is_slot = |pad: &&Pad| pad.drill.is_some_and(|(w, h)| w != h && wanted(pad.kind, w.min(h)));
            (self.d.parts[p.part].refdes.as_str(), self.d.footprint(p.part).pads.iter().filter(is_slot).count())
        };
        let mut out: Vec<(&str, usize)> = self.l.placements.iter().map(one).filter(|(_, n)| *n > 0).collect();
        out.sort_by_key(|(refdes, _)| natural(refdes));
        out
    }

    fn board(&self, p: &mut Page) {
        let (b, o) = (&self.d.board, &self.o);
        let surface = match b.finish {
            Finish::Hasl => "LeadFree HASL",
            Finish::LeadedHasl => "HASL (with lead)",
            Finish::Enig => "ENIG",
        };
        let (hole, pad) = (b.rules.via_drill_mm, b.rules.via_mm);
        let via = if hole >= 0.3 - 1e-6 {
            "0.3 mm / (0.4/0.45 mm)".into()
        } else {
            let price = if vias_cost_more(b) { "it costs extra" } else { "with a pad this wide it costs nothing extra" };
            format!("the one for holes of {} mm in {} mm; {price}", number(hole), number(pad))
        };
        p.say("Choose this, and leave every field that is not in the table as it is.");
        let mut rows = vec![
            ("Base Material", "FR-4".into()),
            ("Layers", b.layers.to_string()),
            ("Dimensions", format!("{} x {} mm", number(b.width_mm), number(b.height_mm))),
            ("PCB Qty", if o.boards > 10 { format!("{}, or the next larger number there is", o.boards) } else { o.boards.to_string() }),
            ("Different Design", "1".into()),
            ("Delivery Format", "Single PCB".into()),
            ("PCB Thickness", format!("{} mm", number(b.thickness_mm))),
            ("PCB Color", capital(&b.color)),
            ("Silkscreen", if b.color == "white" { "Black".into() } else { "White".into() }),
            ("Material Type", "FR4 TG135".into()),
            ("Surface Finish", format!("**{surface}**. The page comes with OSP, which is wrong here")),
            ("Outer Copper Weight", format!("{} oz", number(b.copper_um / 35.0))),
            ("Via Covering", "Tented".into()),
            ("Min via hole size/diameter", via),
            ("Mark on PCB", "Remove Mark".into()),
            ("Electrical Test", "Flying Probe Fully Test".into()),
        ];
        if let Some(build) = b.pressed() {
            let at = rows.iter().position(|r| r.0 == "Outer Copper Weight").map_or(rows.len(), |i| i + 1);
            let named = match b.is_usual_build() {
                true => format!("no requirement. That is {}, which this board is made for", build.name),
                false => format!("**{}**. The distances between the layers were chosen for a reason", build.name),
            };
            rows.splice(at..at, [("Inner Copper Weight", "0.5 oz".into()), ("Stack-up, or impedance control", named)]);
        }
        let rows: Vec<[String; 2]> = rows.into_iter().map(|(field, value)| [field.into(), value]).collect();
        p.table(["field", "choose"], rows);
        match self.narrowest_web() {
            Some((mm, whose)) => {
                p.say(format!(
                    "The solder mask between pads of {whose} is only {mm:.2} mm wide. The factory leaves such webs out unless it is \
                     told not to, and solder then runs from pad to pad. Paste this into the remark for the board (*PCB Remark*):"
                ));
                p.copy("Solder mask bridge is required.");
            }
            None => p.say("Leave the remark for the board (*PCB Remark*) empty: orders with a remark wait longer."),
        }
    }

    /// The narrowest web of solder mask that has to be asked for, and between whose
    /// pads it is. Where there is no copper, or the same net on both sides, no solder has to be held back.
    fn narrowest_web(&self) -> Option<(f64, String)> {
        let mut found: Option<(f64, [PartId; 2])> = None;
        for layer in Face::ALL {
            let soldered = |o: Opening| {
                let Origin::Pad(part, i) = o.origin else { return None };
                let pad = &self.d.footprint(part).pads[i];
                let copper = self.l.placement(part).is_some_and(|p| p.pad_faces(pad).contains(&layer));
                copper.then(|| (o.shape, part, self.d.pad_net(part, pad)))
            };
            let all: Vec<(Shape, PartId, Option<NetId>)> = openings(self.d, self.l, layer).into_iter().filter_map(soldered).collect();
            let near: Vec<Rect> = all.iter().map(|o| o.0.bounds().grown(PLAIN_WEB_MM / 2.0)).collect();
            for (i, a) in all.iter().enumerate() {
                for (k, b) in all.iter().enumerate().skip(i + 1).filter(|(_, b)| a.2.is_none() || a.2 != b.2) {
                    let web = if near[i].touches(&near[k]) { a.0.distance(&b.0) } else { f64::MAX };
                    if web > HAIR_MM && web < found.map_or(PLAIN_WEB_MM - HAIR_MM, |f| f.0) {
                        found = Some((web, [a.1, b.1]));
                    }
                }
            }
        }
        let (web, parts) = found?;
        let [a, b] = parts.map(|part| self.d.parts[part].refdes.clone());
        Some((web, if a == b { a } else { format!("{a} and {b}") }))
    }

    fn assembly(&self, a: &Assembly<'a>, p: &mut Page) {
        p.say("Boards and parts are ordered together, so do not pay yet. Further down on the same page, switch **PCB Assembly** on and choose:");
        let side = match a.sides[..] {
            [Face::Top] => "Top Side",
            [Face::Bottom] => "Bottom Side",
            _ => "Both Sides",
        };
        let mut rows = vec![
            ["type of assembly".into(), format!("**{}**", a.service.name())],
            ["side".into(), side.into()],
            ["how many boards get parts".into(), a.boards.to_string()],
        ];
        rows.push(match a.service {
            Service::Economic => ["tooling holes".into(), "added by the factory".into()],
            Service::Standard => ["edge rails and fiducials".into(), "added by the factory".into()],
        });
        rows.push([
            "*Confirm Parts Placement*".into(),
            "**Yes**. You see the final placement before anything is soldered. It costs 0.45 USD".into(),
        ]);
        let moist: Vec<Placed> = a.placed.iter().filter(|p| p.part.source.bake).copied().collect();
        if !moist.is_empty() {
            let why = format!("**Yes**, for {}: they take up water from the air, which bursts them in the oven", designators(&moist, ", "));
            rows.push(["baking of parts, among the advanced options".into(), why]);
        }
        p.table(["field", "choose"], rows);
        if let Some((um, more)) = self.copper_in_doubt() {
            p.say(format!(
                "The board has copper of {} um ({} oz). The factory's table of the boards that the Economic service takes names layers, thickness, \
                 color, finish and number, and does not say whether it takes such copper. If the page does not let you choose Economic, take \
                 Standard: {more}. The factory then adds edge rails and fiducials in place of tooling holes.",
                number(um),
                number(um / 35.0)
            ));
        }
        let (mut remark, stuck) = match a.service {
            Service::Economic => {
                p.say("The factory drills two or three holes of 1.15 mm of its own, where there is room, to hold the board.");
                (Vec::new(), false)
            }
            Service::Standard => self.rails(a, p),
        };
        remark.extend(self.not_borne(a));
        if remark.is_empty() {
            p.say("Leave the remark for the assembly empty.");
        } else {
            p.say("Paste this into the remark for the assembly:");
            p.copy(&remark.join("\n"));
        }
        if stuck {
            p.say(format!(
                "**Ask the support of the factory before you pay.** It may need a holder, for which it takes {:.2} USD.",
                holder_usd(a.boards)
            ));
        }
        p.say("Press *Confirm*. The page shows both sides of the board once more; go on with *Next*.");
    }

    /// Copper of which nobody knows whether the Economic service takes it, and what the other service asks.
    fn copper_in_doubt(&self) -> Option<(f64, String)> {
        let (um, other) = self.o.in_doubt()?;
        let sum = |o: &Order| charges(o).iter().map(|c| c.usd).sum::<f64>();
        let apart = sum(&other) - sum(&self.o);
        let more = if apart < APART_USD {
            format!(
                "{APART_USD} USD more for this order if the page offers both services, the least that the factory takes between them, and {:.2} USD \
                 {} if it offers only that one",
                apart.abs(),
                if apart < 0.0 { "less" } else { "more" }
            )
        } else {
            format!("{apart:.2} USD more for this order")
        };
        Some((um, more))
    }

    /// What the factory has to mind with the parts that it puts on, as the packages say it.
    fn not_borne(&self, a: &Assembly<'a>) -> Vec<String> {
        let who = |what: Handling, side: Option<Face>| -> Vec<&str> {
            let there = a.placed.iter().filter(|p| side.is_none_or(|s| p.at.face == s) && p.part.source.handling.contains(&what));
            there.map(|p| p.part.refdes.as_str()).collect()
        };
        let mut out = Vec::new();
        // With parts on one side there is a single pass.
        match self.d.soldered_last().filter(|_| a.sides.len() > 1) {
            Some(side) => {
                let (once, last) = (who(Handling::Once, Some(side)), who(Handling::Last, Some(side)));
                let once = (!once.is_empty()).then(|| format!("{} the reflow oven only once", bears(&once)));
                let last = (!last.is_empty()).then(|| format!("{} must not go through the oven before the last pass", last.join(", ")));
                let why: Vec<String> = [once, last].into_iter().flatten().collect();
                out.push(format!("Please solder the {} side last: {}.", if side == Face::Top { "top" } else { "bottom" }, why.join("; ")));
            }
            None => {
                let once = who(Handling::Once, None);
                out.extend((!once.is_empty()).then(|| format!("{} the reflow oven only once.", bears(&once))));
            }
        }
        let wet = who(Handling::NoWash, None);
        if !wet.is_empty() {
            let these = wet.join(", ");
            out.push(format!("Please do not wash the boards, and keep water, cleaning agents and ultrasound away from {these}."));
        }
        let covered = who(Handling::LeaveCover, None);
        if !covered.is_empty() {
            out.push(format!("Please leave the cover or membrane on {} where it is, and dry.", covered.join(", ")));
        }
        out
    }

    /// The dearer service holds the boards by strips along the edges. Returns what to remark on them, and whether nobody knows
    /// where they could be.
    fn rails(&self, a: &Assembly<'a>, p: &mut Page) -> (Vec<String>, bool) {
        let b = &self.d.board;
        let small = b.width_mm.min(b.height_mm) < STANDARD_MM[0].0;
        let more = if small { ", and more where a board does not reach 70 x 70 mm" } else { "" };
        p.say(format!("To hold the board, the factory adds strips of 5 mm to two opposite edges{more}. They are broken off later."));
        let over = self.over_edges(a);
        let names = ["left", "right", "bottom", "top"];
        let taken: Vec<usize> = (0..4).filter(|i| !over[*i].is_empty()).collect();
        if taken.is_empty() {
            p.say("No part reaches over an edge, so they may be anywhere.");
            return (Vec::new(), false);
        }
        let reach: Vec<String> = taken.iter().map(|i| format!("{} over the {} edge", designators(&over[*i], ", "), names[*i])).collect();
        let reach = format!("Seen from the top, parts reach over the board: {}.", reach.join("; "));
        let sides = [("left and right", b.height_mm), ("top and bottom", b.width_mm)];
        let free = [0, 1].into_iter().find(|i| !taken.contains(&(2 * i)) && !taken.contains(&(2 * i + 1)));
        p.say("Parts that reach over an edge must not meet a strip.");
        let how = match free {
            Some(i) => {
                let (edges, mm) = sides[i];
                format!(
                    "Please put the edge rails on the {edges} edges ({} mm long).\nAnything you add at the other edges must keep clear of these parts.",
                    number(mm)
                )
            }
            None => "No two opposite edges are free for edge rails.\nPlease tell us how you will hold the board before you start.".into(),
        };
        (vec![reach, how], free.is_none())
    }

    /// Parts that reach over the left, right, bottom and top edge.
    fn over_edges(&self, a: &Assembly<'a>) -> [Vec<Placed<'a>>; 4] {
        let b = &self.d.board;
        let mut out = [const { Vec::new() }; 4];
        for p in &a.placed {
            let body = self.d.body(p.id);
            let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
            let r = place::rect(p.at, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 }).bounds();
            let beyond = [-r.min.0, r.max.0 - b.width_mm, -r.min.1, r.max.1 - b.height_mm];
            beyond.iter().zip(&mut out).filter(|(mm, _)| **mm > 0.01).for_each(|(_, edge)| edge.push(*p));
        }
        out
    }

    fn lists(&self, p: &mut Page) {
        let row = |what: &str, kind: &str| [what.to_string(), format!("`electronics/{}-{kind}.csv`", self.file)];
        p.table(["the page asks for", "file"], [row("BOM, the list of parts", "bom"), row("CPL, the list of places", "cpl")]);
        p.say("Press *Process BOM & CPL*. The two files belong together: who changes one by hand has to change the other.");
    }

    fn parts(&self, a: &Assembly<'a>, p: &mut Page) {
        let kinds = kinds(self.d, &a.placed);
        p.say(format!(
            "The page lists the parts it has found. There must be **{}, every one ticked**. What is not ticked stays off the board, and \
             nobody asks again.",
            many(kinds.len() as u32, "row")
        ));
        let row = |k: &crate::assembly::Kind| [k.number.into(), k.comment.clone(), k.parts.len().to_string(), designators(&k.parts, ", ")];
        p.table(["part number", "part", "on a board", "designators"], kinds.iter().map(row));
        p.say(format!(
            "**Before you pay, look at the stock of every row.** The page shows how many the shop has. {} are to get parts, so it has to have \
             that many times what the table says, and some to spare: what is there today may be gone tomorrow.",
            many(a.boards, "board")
        ));
        let chips: Vec<String> = a
            .placed
            .iter()
            .filter(|x| self.d.def(x.id).class == PartClass::Mcu)
            .map(|x| format!("{} (`{}`)", x.part.refdes, x.number))
            .collect();
        if !chips.is_empty() {
            p.say(format!(
                "**No substitute for {}.** The program is made for exactly this part number. If somebody offers another one, say no, even \
                 if it is called compatible.",
                chips.join(" and ")
            ));
        }
        p.say(
            "Is one out of stock? Do not pick another one on this page: how a part lies, and which pin is which, belongs to its number. \
             Choose another one in the source and run `nihilo fab` again.",
        );
        let own: Vec<String> = self.own_parts().iter().map(|(id, why)| format!("{} ({why})", self.d.parts[*id].refdes)).collect();
        if !own.is_empty() {
            p.say(format!("Missing on purpose: {}.", own.join(", ")));
        }
    }

    fn placement(&self, a: &Assembly<'a>, p: &mut Page) {
        p.say(
            "The page draws its own pictures of the parts on the board. **This is the most important step: a mistake can still be seen here.** \
             Zoom in until one part fills the window. From afar, even a socket that is turned by half looks right.",
        );
        p.say(
            "Every part must lie on its pads, and its pin 1 or cathode must be where the table says. There our own printing has a round \
             dot. The place of a part is shown when the pointer rests on it.",
        );
        if a.sides.contains(&Face::Bottom) {
            p.say("On the solder side, left and right are meant as you see them when you look at that side.");
        }
        let (plain, directed): (Vec<Placed>, Vec<Placed>) = a.placed.iter().partition(|p| self.has_no_direction(p));
        for (sure, title) in [
            (
                CplProof::Guessed,
                "Look at these before all others. Nobody has looked at their drawings yet, and the angle is only that of most parts in such a case:",
            ),
            (CplProof::Compared, "Look at these first. We know of nobody who has seen them in this preview at the angle in our list:"),
            (CplProof::Alike, "Then at these. Parts that the factory draws alike were right in its preview:"),
            (CplProof::Seen, "These have been right in its preview before:"),
        ] {
            let rows: Vec<[String; 5]> = directed.iter().filter(|p| p.frame.proof == sure).map(|p| self.look(p)).collect();
            if !rows.is_empty() {
                p.say(title);
                p.table(["part", "what it is", "place in mm", "angle", "look for"], rows);
            }
        }
        if !plain.is_empty() {
            p.say(format!("These have no direction and only have to lie along their two pads: {}.", designators(&plain, ", ")));
        }
        p.say("**Something is wrong?** Do not pay.");
        p.list([
            "A part lies in the right place, but its pin 1 is elsewhere: the angle is wrong. It stands behind `cpl` in the package of the \
             part. Add what is missing, counter-clockwise as you see it, run `nihilo fab` again and upload the new list."
                .to_string(),
            "A part lies beside its pads: its place is wrong. That is the pair of millimetres behind `cpl`.".into(),
            "All parts are off by the same: the page counts from another corner than the lower left one of the board. Show it to the \
             support of the factory."
                .into(),
        ]);
    }

    fn has_no_direction(&self, p: &Placed) -> bool {
        !self.d.has_direction(p.id)
    }

    fn look(&self, p: &Placed) -> [String; 5] {
        let (x, y, rot) = p.listed();
        let side = if p.at.face == Face::Bottom { ", solder side" } else { "" };
        let mind = p.part.source.look_for.as_ref().map_or(String::new(), |more| format!("; {more}"));
        let what = comment(p.part, self.d.def(p.id));
        [p.part.refdes.clone(), what, format!("{x:.2}, {y:.2}{side}"), number(rot), self.direction(p) + &mind]
    }

    /// How one sees that a part lies the right way round.
    fn direction(&self, p: &Placed) -> String {
        let f = self.d.footprint(p.id);
        // As seen from the side the part is on.
        let seen = |from: (f64, f64), to: (f64, f64)| {
            let (a, b) = (p.at.apply(from), p.at.apply(to));
            (if p.at.face == Face::Bottom { a.0 - b.0 } else { b.0 - a.0 }, b.1 - a.1)
        };
        if let Some(e) = &f.edge {
            let faces = match e.faces {
                Side::Left => (-1.0, 0.0),
                Side::Right => (1.0, 0.0),
                Side::Top => (0.0, 1.0),
                Side::Bottom => (0.0, -1.0),
            };
            return format!("its opening looks {}, over the edge", towards(seen((0.0, 0.0), faces)));
        }
        let Some(pad) = self.marked(p.id) else { return "it covers its pads; no dot is printed for it".into() };
        let (x, y, _) = self.d.body(p.id).offset_mm;
        format!("{} {}, at the dot", self.pin_name(p.id, pad), corner(seen((x, y), (pad.x, pad.y))))
    }

    /// The pad next to the printed dot.
    fn marked(&self, part: PartId) -> Option<&'a Pad> {
        let f = self.d.footprint(part);
        let (x, y) = f.pin1_mark?;
        f.pads.iter().min_by(|a, b| (a.x - x).hypot_(a.y - y).total_cmp(&(b.x - x).hypot_(b.y - y)))
    }

    /// A pin in the words of a data sheet.
    fn pin_name(&self, part: PartId, pad: &Pad) -> String {
        let def = self.d.def(part);
        let name = self.d.pad_pin(part, pad).map_or("", |r| def.pins[r.pin].name.as_str());
        match (def.class, name) {
            (PartClass::Diode | PartClass::Led, "K") => "the cathode".into(),
            (PartClass::Diode | PartClass::Led, "A") => "the anode".into(),
            (_, name) if name.is_empty() || name == pad.num => format!("pin {}", pad.num),
            (_, name) => format!("pin {} ({name})", pad.num),
        }
    }

    /// The factory's bill: its sum, and its positions.
    fn bill(&self) -> (f64, Vec<[String; 3]>) {
        let mut rows: Vec<(String, f64, String)> = charges(&self.o).into_iter().map(|c| (c.what.into(), c.usd, c.basis.en)).collect();
        let lines: Vec<BomLine> = parts(&self.o).into_iter().filter(|p| p.by_assembler).map(|p| p.line).collect();
        if !lines.is_empty() {
            let unknown: Vec<&str> = lines.iter().filter(|b| b.usd.is_none()).map(|b| b.refdes[0].as_str()).collect();
            let more = if unknown.is_empty() { String::new() } else { format!("; the price of {} is not known", unknown.join(", ")) };
            let basis = format!("smallest orders included, piece by piece in `electronics/purchase.csv`{more}");
            rows.push(("parts".into(), lines.iter().filter_map(|b| b.usd).sum(), basis));
        }
        let sum: f64 = rows.iter().map(|r| r.1).sum();
        let each = sum / f64::from(self.o.devices);
        rows.push(("**together**".into(), sum, format!("{each:.2} for one of {}", many(self.o.devices, "device"))));
        (sum, rows.into_iter().map(|(what, usd, basis)| [what, format!("{usd:.2}"), basis]).collect())
    }

    /// What the factory asks and what is bought elsewhere, which together are the price that the report tells.
    fn whole_bill(&self) -> String {
        let (d, o) = (self.d, &self.o);
        let parts = parts(o).into_iter().filter(|p| !p.by_assembler && !p.line.source.owned).map(|p| p.line);
        let around = [
            screws(d, o.devices, self.beside.screw_mm),
            door_screws(d, o.devices, self.beside.door_mm),
            magnets(d, o.devices),
            feet(d, o.devices),
            shaft_magnets(d, o.devices),
        ];
        let lines: Vec<BomLine> = parts.chain(around.into_iter().flatten()).collect();
        let elsewhere: f64 = lines.iter().filter_map(|b| b.usd).sum();
        let factory = self.bill().0;
        let mut out = format!("about {factory:.0} USD");
        if elsewhere >= 0.005 {
            out += &format!(" to the factory and {elsewhere:.2} USD for what you buy yourself");
        }
        if o.devices > 1 {
            out += &format!(", {:.2} USD a device", (factory + elsewhere) / f64::from(o.devices));
        }
        out
    }

    fn price(&self, p: &mut Page) {
        p.say("This is what the public price lists of the factory give for this order:");
        p.table(["position", "USD", "how it comes about"], self.bill().1);
        p.say(
            "Shipping, customs and taxes come on top. As a measure: 5 boards of 100 x 100 mm to the United States by UPS were estimated at \
             26 USD, 100 of them at 55 USD. The factory also takes a few pieces more of small parts, because machines lose some. Does the \
             page ask for much more? See which position it is before you go on. Often a field of the steps above is set differently.",
        );
        if self.o.devices != self.d.limits.quantity {
            p.say(format!(
                "`electronics/purchase.csv` is for {}, as the source says, not for this order.",
                many(self.d.limits.quantity, "device")
            ));
        }
    }

    /// What whoever has the boards in hands has to mind with the parts on them.
    fn kept_whole(&self) -> Vec<String> {
        let who = |what: Handling| -> Vec<&str> {
            let here = self.d.delivered_parts().filter(|(id, _)| !self.d.def(*id).off_board);
            here.filter(|(_, p)| p.source.handling.contains(&what)).map(|(_, p)| p.refdes.as_str()).collect()
        };
        let mut out = Vec::new();
        let once = who(Handling::Once);
        if !once.is_empty() {
            out.push(format!("{} the reflow oven only once: a board that has been through must not go in again.", bears(&once)));
        }
        let wet = who(Handling::NoWash);
        if !wet.is_empty() {
            out.push(format!("Do not wash the boards: keep water, cleaning agents and ultrasound away from {}.", wet.join(", ")));
        }
        let covered = who(Handling::LeaveCover);
        if !covered.is_empty() {
            out.push(format!("Leave the cover or membrane on {} where it is, and dry.", covered.join(", ")));
        }
        out
    }

    fn arrival(&self, p: &mut Page) {
        let (d, o) = (self.d, &self.o);
        let mut todo: Vec<String> = Vec::new();
        if let Some(a) = &o.assembly {
            todo.push(format!(
                "Count them. Sometimes fewer than the {} come with parts on; the factory refunds what is missing.",
                a.boards
            ));
            if a.service == Service::Standard {
                todo.push("Break the strips off the edges before you solder or fit anything.".into());
            }
            todo.push(
                "Compare the direction of the parts with the pictures in `report/`. The factory has tried nothing: the boards have never \
                 had power."
                    .into(),
            );
        }
        let bare = o.boards - o.assembly.as_ref().map_or(o.devices, |a| a.boards).min(o.boards);
        if bare > 0 {
            todo.push(format!(
                "{} left over. Keep them for trying things out.",
                if bare == 1 { "1 bare board is".into() } else { format!("{bare} bare boards are") }
            ));
        }
        if d.board.finish == Finish::LeadedHasl {
            todo.push("There is lead in the solder. Wash your hands after touching the boards.".into());
        }
        todo.extend(self.kept_whole());
        if !self.own_parts().is_empty() {
            todo.push("Solder [what is left to you](#what-you-buy-and-solder-yourself).".into());
        }
        let load = match d.mcus().count() {
            0 => "Test",
            1 => "Load the program from `firmware/` and test",
            _ => "Load the programs from `firmware/`, each into its own chip, and test",
        };
        let before = if d.enclosure.is_some() { ", before you close the enclosure" } else { "" };
        todo.push(match self.beside.untested {
            true => format!(
                "{load} every board{before}. How is not worked out yet: the boards can be ordered meanwhile, and `nihilo fab`, run to its end, \
                 puts the test into `test/` and tells here how it is used."
            ),
            false => format!(
                "{load} every board{before}: `python3 test/test.py` leads through it and keeps the list. With `--practise` it shows how, \
                 without any board.{}",
                if self.beside.jig { " `test/jig.md` tells how the jig for it is printed, put together and wired." } else { "" }
            ),
        });
        let leads = self.leads();
        if !leads.is_empty() {
            todo.push(format!(
                "Only then solder in {} by the leads, as told [below](#the-leads-you-solder-yourself): the test feeds the board at the same holes.",
                self.names(leads.keys())
            ));
        }
        if !self.beside.no_jig.is_empty() {
            todo.push(format!(
                "**There is no jig for this test.** Hold the contacts by hand or solder wires to them, as `test/jig.md` tells, or change \
                 the board before you order: {}.",
                self.beside.no_jig.join("; ")
            ));
        }
        p.list(todo);
        if !self.beside.unfound.is_empty() {
            p.say("**A board that passes the test can still have a mistake.** Of those that the test does not find these are the most. Look for them with a magnifier:");
            p.list(self.beside.unfound.iter().cloned());
        }
        let unnamed = unnamed(d, self.l).into_iter().filter(|at| !d.is_bare(at.part));
        let places: Vec<String> = unnamed.map(|at| format!("{} at {:.1}, {:.1}", d.parts[at.part].refdes, at.x_mm, at.y_mm)).collect();
        if !places.is_empty() {
            p.say(format!(
                "The names of these parts are not printed on the board, for they found no room. This is where they are, in mm from the left and from \
                 the lower edge, seen from the component side: {}.",
                places.join("; ")
            ));
        }
    }

    /// Off-board parts whose leads are soldered into holes of the board: each lead with the hole that it goes into.
    fn leads(&self) -> BTreeMap<PartId, Vec<(usize, PinRef)>> {
        let d = self.d;
        let mut out: BTreeMap<PartId, Vec<(usize, PinRef)>> = BTreeMap::new();
        let plugged = |net: NetId| d.pins_on(net).any(|(r, _)| d.def(r.part).class == PartClass::Connector && d.def(r.part).on_board());
        for (id, part) in d.parts.iter().enumerate().filter(|(id, _)| d.def(*id).off_board) {
            let nets = || part.pins.iter().enumerate().filter_map(|(pin, net)| Some((pin, (*net)?)));
            let hole = |net: NetId| d.pins_on(net).map(|(r, _)| r).find(|r| d.def(r.part).takes_wires());
            // Ground goes to every connector: one lead that can go nowhere but into a hole tells that the part has no plug.
            if nets().any(|(_, net)| hole(net).is_some() && !plugged(net)) {
                out.insert(id, nets().filter_map(|(pin, net)| Some((pin, hole(net)?))).collect());
            }
        }
        out
    }

    fn names<'i>(&self, parts: impl IntoIterator<Item = &'i PartId>) -> String {
        parts.into_iter().map(|id| self.d.parts[*id].refdes.as_str()).collect::<Vec<_>>().join(", ")
    }

    fn soldered_leads(&self, p: &mut Page) {
        let (d, leads) = (self.d, self.leads());
        if leads.is_empty() {
            return;
        }
        p.title(2, "The leads you solder yourself");
        let row = |(id, (pin, hole)): (PartId, &(usize, PinRef))| {
            let place = self.l.placement(hole.part).and_then(|at| {
                let mut pads = at.pads(d.footprint(hole.part));
                pads.find(|(pad, ..)| d.pad_pin(hole.part, pad) == Some(*hole)).map(|(_, at, _)| format!("{:.1}, {:.1}", at.0, at.1))
            });
            let hole = format!("{}, {}", d.parts[hole.part].refdes, d.def(hole.part).pins[hole.pin].name);
            [d.parts[id].refdes.clone(), d.def(id).pins[*pin].name.clone(), hole, place.unwrap_or_default()]
        };
        let rows = leads.iter().flat_map(|(id, all)| all.iter().map(|lead| (*id, lead)));
        p.table(["part", "its lead", "goes into", "place in mm"], rows.map(row).collect::<Vec<_>>());
        p.say("Places are counted from the lower left corner of the board, seen from the component side.");
        let mut todo = Vec::new();
        for (id, all) in &leads {
            let (def, name) = (d.def(*id), &d.parts[*id].refdes);
            if def.class == PartClass::Battery {
                // What protects a board from a cell the wrong way round may be fed by the cable and let it in.
                todo.push("Pull every cable out of the board first.".into());
                todo.push(format!(
                    "**{name} is always live. Never cut both leads at once:** the cutter joins them, and the cell can burn. Cut one lead and wrap \
                     its bare end in tape. Only then cut the other one."
                ));
            }
            if let Some(plug) = &def.plug {
                todo.push(format!("Its plug, {plug}, comes off: the leads of {name} go into the holes without it."));
            }
            if def.class == PartClass::Battery && all.len() > 1 {
                todo.push("Solder minus first. Take the tape off plus when minus is in its hole and has cooled down.".into());
            }
        }
        todo.push("Look twice which lead is which: the colours of the leads are no proof, a meter is.".into());
        todo.push("Put a drop of glue on the leads beside the holes. Solder makes them stiff, and they break there.".into());
        p.list(todo);
    }

    /// Real parts that the assembler does not fit, and why.
    fn own_parts(&self) -> Vec<(PartId, &'static str)> {
        let fitted: Vec<PartId> = self.o.assembly.iter().flat_map(|a| &a.placed).map(|p| p.id).collect();
        let left = self.d.real_parts().filter(|(id, _)| !self.d.is_bare(*id) && !fitted.contains(id));
        let mut out: Vec<(PartId, &str)> = left
            .map(|(id, p)| match &p.source {
                s if s.owned => (id, "you have it already"),
                s if s.by_hand => (id, "fitted by hand"),
                s if s.lcsc.is_none() => (id, "the factory has no number for it"),
                s if s.cpl.is_none() => (id, "nobody knows how the factory draws it"),
                _ => (id, "it has no place on the board"),
            })
            .collect();
        out.sort_by_key(|(id, _)| natural(&self.d.parts[*id].refdes));
        out
    }

    fn loose(&self, p: &mut Page) {
        if !self.d.board.bodies.is_empty() {
            p.title(2, "What lies over the board");
        }
        for l in &self.d.board.bodies {
            let side = if l.side == Face::Bottom { "solder" } else { "component" };
            let turned = if l.rot_deg == 0.0 { String::new() } else { format!(", turned by {} degrees", number(l.rot_deg)) };
            p.say(format!(
                "Fix the {} over the {side} side, {} mm from the board, its middle {} mm from the left and {} mm from the lower edge{turned}. \
                 It may press on no part.",
                l.name,
                number(l.above_mm),
                number(l.x_mm),
                number(l.y_mm)
            ));
        }
    }

    fn by_hand(&self, p: &mut Page) {
        let screws = screws(self.d, self.o.devices, self.beside.screw_mm);
        let doors = door_screws(self.d, self.o.devices, self.beside.door_mm);
        let own = self.own_parts();
        let beside: Vec<&str> =
            self.d.parts.iter().enumerate().filter(|(id, _)| self.d.def(*id).off_board).map(|(_, p)| p.refdes.as_str()).collect();
        let (there, wanted): (Vec<_>, Vec<_>) =
            parts(&self.o).into_iter().filter(|p| !p.by_assembler).map(|p| p.line).partition(|b| b.source.owned);
        let (wired, bought): (Vec<_>, Vec<_>) = wanted.into_iter().partition(|b| b.refdes.iter().all(|r| beside.contains(&owner(r))));
        self.at_hand(p, &there, &beside);
        self.off_board(p, &wired);
        if own.is_empty() && screws.is_empty() && bought.is_empty() {
            return;
        }
        let buys = !bought.is_empty() || !screws.is_empty();
        p.title(2, if buys { "What you buy and solder yourself" } else { "What you solder yourself" });
        let mut rows: Vec<[String; 5]> = Vec::new();
        for b in bought {
            let mut wanted: Vec<&str> = b.refdes.iter().map(|r| owner(r)).collect();
            wanted.dedup();
            let name = [b.source.maker.as_str(), &b.source.mpn].join(" ");
            let what = format!("{}{}, {}", b.value.map_or(String::new(), |v| format!("{v} ")), b.description, name.trim());
            rows.push([
                wanted.join(", "),
                what.trim_end_matches([',', ' ']).into(),
                b.source.lcsc.clone().unwrap_or_default(),
                b.buy.to_string(),
                price(&b),
            ]);
        }
        let magnets = magnets(self.d, self.o.devices);
        let feet = feet(self.d, self.o.devices);
        for b in screws.iter().chain(&doors).chain(&magnets).chain(&feet) {
            rows.push(["enclosure".into(), format!("{}, {}", b.description, b.source.mpn), String::new(), b.buy.to_string(), price(b)]);
        }
        let turning = shaft_magnets(self.d, self.o.devices);
        for b in &turning {
            rows.push([b.description.clone(), b.source.mpn.clone(), String::new(), b.buy.to_string(), price(b)]);
        }
        if buys || !turning.is_empty() {
            p.table(["for", "what", "number at lcsc.com", "pieces", "USD"], rows);
            p.say(format!("That is for {}. Any shop will do.", many(self.o.devices, "device")));
        }
        for m in &self.d.board.shaft_magnets {
            let from = match (m.outside, m.half(self.d)) {
                (false, _) => "the top of the chip",
                (true, Face::Top) => "the outside of the lid",
                (true, Face::Bottom) => "the outside of the base",
            };
            let (low, high) = (number(m.gap_mm.min), number(m.gap_mm.max));
            let gap = if low == high { low } else { format!("{low} to {high}") };
            p.say(format!(
                "The magnet over {} goes on the end of the shaft, its poles to the left and right of the axis and not above each other, \
                 {gap} mm from {from}.",
                self.d.parts[m.over].refdes
            ));
        }
        if !own.is_empty() {
            p.say("How the parts are soldered:");
            p.list(own.iter().map(|(id, _)| self.solder(*id)));
        }
        if !screws.is_empty() {
            let count: u32 = screws.iter().map(|b| b.count).sum();
            let length = match self.beside.screw_mm {
                Some(mm) => format!("They are {} mm long, without the head: longer ones come out of the lid.", number(mm)),
                None => "How long they must be is said where the enclosure was built, not here.".into(),
            };
            let plastic = self.d.enclosure.as_ref().map_or(String::new(), |e| format!(" in {}", e.material));
            p.say(format!(
                "The enclosure is printed{plastic} from the files in `mechanics/` and closed from below with {}. {length}",
                many(count, "screw")
            ));
            if let Some(b) = doors.first() {
                let length = self.beside.door_mm.map_or(String::new(), |mm| format!(", {} mm long: others", number(mm)));
                let length = if length.is_empty() { ". Longer ones".to_string() } else { length };
                p.say(format!(
                    "What is called `door` in `mechanics/` closes a hole in the case with {}{length} go through to the board or do not hold. \
                     They cut their thread into the plastic: turn them in by hand, and not a hundred times. A `lid-door` is printed turned over, as the lid.",
                    many(b.count, "screw")
                ));
            }
            if !magnets.is_empty() {
                p.say(
                    "Glue the magnets into their seats inside before the board goes in: they sit behind 0.8 mm of plastic, one layer of \
                     glue behind them. Hold each against what it shall stick to first, so that the right side looks out.",
                );
            }
            if !feet.is_empty() {
                p.say("Stick the four feet into their seats, the round hollows on the outside of the floor. The case stands on them, not on its screws.");
            }
            if let Some(side) = self.d.enclosure.as_ref().and_then(|e| e.stands_on) {
                p.say(format!(
                    "The device stands on its {} side, as one looks at the board from above. Print `stand` from `mechanics/` on its wide flat \
                     face and push the closed case into its slot, with the lid on the side of the file.",
                    format!("{side:?}").to_lowercase()
                ));
            }
            let pressed = |id| self.d.body(id).openings.iter().any(|o| o.kind == OpeningKind::Button);
            let plungers = if self.d.real_parts().any(|(id, _)| pressed(id)) {
                ", what presses a button standing on the end that touches it"
            } else {
                ""
            };
            let turned = self.d.real_parts().filter(|(id, _)| self.d.body(*id).openings.iter().any(|o| o.kind == OpeningKind::Shaft));
            let turned: Vec<String> = turned.map(|(_, part)| part.refdes.clone()).collect();
            if !turned.is_empty() {
                p.say(format!(
                    "The shaft of {} comes out of the case bare. The knob that goes onto it is in no list here: buy or print one that fits the shaft as \
                     the datasheet draws it, and push it on when the case is closed.",
                    turned.join(", ")
                ));
            }
            p.say(format!(
                "On the printer the base lies as in its file and the lid turned over{plungers}: with a nozzle of 0.4 mm and layers of 0.2 mm \
                 nothing needs supports. Nobody has printed this enclosure yet. Try it with one board before you print them all."
            ));
        }
    }

    /// What the source calls `owned`.
    fn at_hand(&self, p: &mut Page, lines: &[BomLine], beside: &[&str]) {
        if lines.is_empty() {
            return;
        }
        p.title(2, "What you have already");
        let row = |b: &BomLine| {
            let name = [b.source.maker.as_str(), &b.source.mpn].join(" ");
            let what = format!("{}{}, {}", b.value.map_or(String::new(), |v| format!("{v} ")), b.description, name.trim());
            let goes = if b.refdes.iter().all(|r| beside.contains(&r.as_str())) { "connected to the board" } else { "soldered by you" };
            let needed = b.count.saturating_mul(self.o.devices);
            [b.refdes.join(", "), what.trim_end_matches([',', ' ']).into(), goes.into(), needed.to_string()]
        };
        p.table(["part", "what", "how", "pieces"], lines.iter().map(row).collect::<Vec<_>>());
        p.say(format!(
            "That is for {}, and in no price of this sheet: the source says `owned`. Count them before you order.",
            many(self.o.devices, "device")
        ));
    }

    /// Motors, batteries and cables.
    fn off_board(&self, p: &mut Page, lines: &[BomLine]) {
        if lines.is_empty() {
            return;
        }
        p.title(2, "What you buy and connect to the board");
        let row = |b: &BomLine| {
            let name = [b.source.maker.as_str(), &b.source.mpn].join(" ");
            let from = b.source.supplier.clone().unwrap_or_default();
            [b.refdes.join(", "), format!("{}, {}", b.description, name.trim()), from, b.buy.to_string(), price(b)]
        };
        p.table(["part", "what", "from", "pieces", "USD"], lines.iter().map(row).collect::<Vec<_>>());
        let leads = self.leads();
        let soldered: Vec<&PartId> =
            leads.keys().filter(|id| lines.iter().any(|b| b.refdes.contains(&self.d.parts[**id].refdes))).collect();
        let rest = lines.iter().map(|b| b.refdes.len()).sum::<usize>() > soldered.len();
        let how = match (&soldered[..], rest) {
            ([], _) => "None of it is soldered to the board.".into(),
            (some, rest) => format!(
                "**{} {} soldered to the board by {} leads**, see [below](#the-leads-you-solder-yourself).{}",
                self.names(some.iter().copied()),
                if some.len() == 1 { "is" } else { "are" },
                if some.len() == 1 { "its" } else { "their" },
                if rest { " The rest is not." } else { "" }
            ),
        };
        p.say(format!("That is for {}. {how}", many(self.o.devices, "device")));
        for part in self.d.parts.iter().filter(|x| self.d.defs[x.def].off_board) {
            if let Some(more) = &part.source.fitting {
                p.say(format!("**{}**: {more}", part.refdes));
            }
        }
    }

    /// The case, brackets and the like, which no factory of boards makes.
    fn solids(&self, p: &mut Page) {
        let (all, case) = (&self.beside.solids, &self.beside.case);
        if all.is_empty() && case.is_empty() {
            return;
        }
        p.title(2, "What else belongs to it");
        let files = |at: &str, exact: bool| format!("`mechanics/{at}.stl`{}", if exact { ", `.step`" } else { "" });
        let price = |printed: bool, material: &str| match Plastic::named(material) {
            Some(_) if printed => "only its plastic is known: ask",
            _ => "no price: ask",
        };
        let plastic = self.d.enclosure.as_ref().map_or("", |e| &e.material);
        let mut rows: Vec<[String; 5]> = Vec::new();
        for name in case {
            let how = if plastic.is_empty() { "printed".into() } else { format!("printed, {plastic}") };
            rows.push([name.clone(), how, self.o.devices.to_string(), files(name, true), price(true, plastic).into()]);
        }
        let row = |b: &OwnSolid| {
            let files = if b.bought { "none: it is bought".into() } else { files(&format!("solids/{}", b.name), b.exact) };
            [b.name.clone(), b.how.clone(), (b.count * self.o.devices).to_string(), files, price(b.printed, &b.material).into()]
        };
        rows.extend(all.iter().map(row));
        p.table(["part", "how", "pieces", "files", "USD"], rows);
        p.say(format!(
            "That is for {}. An STL file is for a printer and lies as it is printed; a workshop takes the STEP file. Nobody has made \
             them yet: try one before you make them all.",
            many(self.o.devices, "device")
        ));
    }

    fn solder(&self, id: PartId) -> String {
        let (d, f, body) = (self.d, self.d.footprint(id), self.d.body(id));
        let side = self.l.placement(id).map_or(place::face(d, id), |p| p.face);
        let mut out = format!("**{}**, {}: it goes on the {}", d.parts[id].refdes, d.def(id).brief, side_name(side));
        if let Some(pad) = self.marked(id) {
            out += &format!(", {} at the printed dot", self.pin_name(id, pad));
        }
        out += ".";
        for a in &d.def(id).accessories {
            out += &format!(" It needs {} x {}.", a.count, a.brief);
        }
        if body.offset_mm.2 > 0.0 {
            out += &format!(" Its lowest point is {} mm above the board.", number(body.offset_mm.2));
        }
        let count = |kind: PadKind| f.pads.iter().filter(|p| p.kind == kind).count() as u32;
        let (flat, through) = (count(PadKind::Smd), count(PadKind::Tht));
        if flat > 0 {
            out += &format!(" Solder its {} on the surface.", many(flat, "pad"));
        }
        if through > 0 {
            out += &format!(" Solder its {} from the {}.", many(through, "pin"), side_name(side.other()));
        }
        let below = body.leads_mm - d.board.thickness_mm;
        if below > 0.05 {
            out += &format!(" No more than {} mm may stand out there; cut off the rest.", number((below * 10.0).round() / 10.0));
        }
        if let Some(more) = &d.parts[id].source.fitting {
            out += &format!(" {more}");
        }
        out
    }

    fn untried(&self, p: &mut Page) {
        if self.beside.untried.is_empty() {
            return;
        }
        p.title(2, "Broken parts that nobody has judged");
        p.say(
            "What the device does when one of its parts breaks was played for all others, `report/faults.md` has them. Of these nobody can say \
             whether anything dangerous follows:",
        );
        p.list(self.beside.untried.iter().cloned());
    }

    fn unverified(&self, p: &mut Page) {
        let (d, o, b) = (self.d, &self.o, &self.d.board);
        p.title(2, "What nobody has verified");
        let mut open: Vec<String> = Vec::new();
        open.push(format!(
            "The prices. They were read from public lists on {AS_OF} and added up; the factory has not been asked about this board."
        ));
        if b.layers == 2 && (![5, 10, 30, 100].contains(&o.boards) || b.width_mm.max(b.height_mm) > 100.0) {
            open.push(
                "The price of the bare boards. It lies between or beyond those that were read: 5, 10, 30 and 100 boards of 100 x 100 mm."
                    .into(),
            );
        }
        let unlike = unlike_quoted(b);
        if !unlike.is_empty() {
            open.push(format!(
                "Whether the boards cost more with {}. The prices that were read are for green boards of 1.6 mm.",
                unlike.into_iter().map(|x| x.en).collect::<Vec<_>>().join(", ")
            ));
        }
        let least_web = if ["black", "white"].contains(&b.color.as_str()) { 0.13 } else { 0.1 };
        if let Some((mm, whose)) = self.narrowest_web().filter(|w| w.0 < least_web - HAIR_MM) {
            open.push(format!(
                "The solder mask between pads of {whose}. It is {mm:.2} mm wide; the least the factory names for {} is {least_web} mm.",
                b.color
            ));
        }
        let covered = dots_over_vias(d, self.l);
        if !covered.is_empty() {
            let who: Vec<&str> = covered.iter().map(|p| d.parts[*p].refdes.as_str()).collect();
            open.push(format!(
                "The printed dots at pin 1 of {}. There is no room for them but over the hole of a via, where they may come out broken.",
                who.join(", ")
            ));
        }
        let narrow = self.slots(|kind, mm| kind == PadKind::Tht && mm < PLAIN_SLOT_MM - 1e-6);
        if !narrow.is_empty() {
            let who: Vec<&str> = narrow.iter().map(|(r, _)| *r).collect();
            open.push(format!(
                "The plated slots of {}. The factory's list of what it can make allows them from 0.5 mm, two of its articles from {PLAIN_SLOT_MM} mm.",
                who.join(", ")
            ));
        }
        let bare_slot = |h: &nihilo_geom::copper::Hole| {
            let round = |part: PartId, i: usize| d.footprint(part).pads[i].drill.is_none_or(|(w, h)| w == h);
            !h.plated && matches!(h.origin, Origin::Pad(part, i) if !round(part, i))
        };
        if d.board.layers > 2 {
            open.push(
                "How the page calls the fields for the layers inside, and what boards with more than two layers cost. Nobody has ordered \
                 one with this sheet yet, and the bill above is an estimate."
                    .into(),
            );
        }
        if holes(d, self.l).iter().any(bare_slot) {
            open.push("The slots without copper. They are in the drill file, but the factory asks for them in the outline. Look for them in its viewer.".into());
        }
        if let Some(a) = &o.assembly {
            self.unverified_assembly(a, &mut open);
        }
        if self.beside.screw_mm.is_none() && !screws(d, o.devices, None).is_empty() {
            open.push("The length of the screws: this sheet does not know it.".into());
        }
        open.push("That the finished board works. It was calculated and simulated; the first one in your hands is the first proof.".into());
        p.list(open);
    }

    fn unverified_assembly(&self, a: &Assembly<'a>, open: &mut Vec<String>) {
        let b = &self.d.board;
        if let Some((um, more)) = self.copper_in_doubt() {
            open.push(format!(
                "Whether the Economic service takes boards with copper of {} um. No public page of the factory says it. The Standard one is {more}.",
                number(um)
            ));
        }
        let of = |proof| a.placed.iter().filter(|p| !self.has_no_direction(p) && p.frame.proof == proof).copied().collect::<Vec<Placed>>();
        for (proof, origin) in [
            (CplProof::Guessed, "They are those of most parts in such a case: nobody has looked at the drawings of these."),
            (CplProof::Compared, "They come from comparing drawings, not from the factory's preview."),
        ] {
            let unseen = of(proof);
            if !unseen.is_empty() {
                open.push(format!("The angles of {}. {origin}", designators(&unseen, ", ")));
            }
        }
        let aside = |p: &&Placed| p.at.face == Face::Bottom && p.part.source.cpl.is_some_and(|c| (c.x_mm, c.y_mm) != (0.0, 0.0));
        let below: Vec<Placed> = a.placed.iter().filter(aside).copied().collect();
        if !below.is_empty() {
            open.push(format!(
                "The places of {} on the solder side. The factory draws them around another point than we do, and how it counts there was \
                 read from the code of a tool, not seen.",
                designators(&below, ", ")
            ));
        }
        open.push(
            "That the factory counts places from the lower left corner of the board. None of its pages says so; its own tools do. You see \
             it as soon as parts lie on their pads."
                .into(),
        );
        let (short, long) = (b.width_mm.min(b.height_mm), b.width_mm.max(b.height_mm));
        let (most_short, most_long) = STANDARD_MM[1];
        if short > most_short || long > most_long {
            open.push(format!(
                "Whether the factory puts parts on a board this large: it names {most_short} x {most_long} mm as the limit."
            ));
        }
        if a.service == Service::Standard && self.over_edges(a).iter().any(|e| !e.is_empty()) {
            open.push(format!(
                "Whether parts over the edge need a holder, for which the factory takes {:.2} USD. Its pages about these parts do not ask for \
                 one.",
                holder_usd(a.boards)
            ));
        }
        let hidden: Vec<Placed> = a.placed.iter().filter(|p| hides_its_joints(&self.d.footprint(p.id).name)).copied().collect();
        if !hidden.is_empty() {
            open.push(format!(
                "Whether the factory takes X-ray pictures of {}, whose joints lie under the part. Then it asks for {:.2} USD more.",
                designators(&hidden, ", "),
                x_ray_usd(hidden.len() as u32 * a.boards)
            ));
        }
        if a.placed.iter().any(|p| p.part.source.bake) {
            open.push("What the baking costs. The factory names no price.".into());
        }
        if let Some(day) = a.placed.iter().filter_map(|p| p.part.source.as_of.as_deref()).min() {
            open.push(format!("Whether all parts are still in stock at these prices. The oldest was looked up on {day}."));
        }
    }
}

/// Packages without leads at their sides, by the name of the land pattern.
fn hides_its_joints(footprint: &str) -> bool {
    ["DFN", "QFN", "BGA", "LGA", "CSP"].iter().any(|kind| footprint.to_ascii_uppercase().contains(kind))
}

/// Which corner or side of a part a direction points to.
fn corner((x, y): (f64, f64)) -> &'static str {
    let along = |a: f64, b: f64| a.abs() < 0.35 * b.abs();
    match (x < 0.0, y < 0.0) {
        (true, _) if along(y, x) => "on the left",
        (false, _) if along(y, x) => "on the right",
        (_, true) if along(x, y) => "at the bottom",
        (_, false) if along(x, y) => "at the top",
        (true, false) => "at the upper left",
        (false, false) => "at the upper right",
        (true, true) => "at the lower left",
        (false, true) => "at the lower right",
    }
}

fn towards((x, y): (f64, f64)) -> &'static str {
    match (x.abs() > y.abs(), x < 0.0, y < 0.0) {
        (true, true, _) => "to the left",
        (true, false, _) => "to the right",
        (false, _, true) => "down",
        (false, _, false) => "up",
    }
}

fn side_name(side: Face) -> &'static str {
    match side {
        Face::Top => "component side",
        Face::Bottom => "solder side",
    }
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + letters.as_str())
}

fn many(n: u32, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

fn price(b: &BomLine) -> String {
    b.usd.map_or("not known".into(), |usd| format!("{usd:.2}"))
}
