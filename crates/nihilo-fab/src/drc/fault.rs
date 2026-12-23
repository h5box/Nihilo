//! Collects what is wrong and says it once for each cause.

use super::scene::EPS_MM;
use nihilo_geom::Point;
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// Whom a fault concerns. Faults between the same two are repaired together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    Part(PartId),
    /// Tracks and vias of a net.
    Wires(NetId),
    /// Poured copper of a net.
    Area(NetId),
    Screw(usize),
    Edge,
    /// Index in the texts of the layout.
    Text(usize),
    /// What the source asks for.
    Rules,
}

impl Owner {
    fn name(self, d: &Design) -> String {
        match self {
            Owner::Part(p) => d.parts[p].path.clone(),
            Owner::Wires(n) => d.nets[n].name.clone(),
            Owner::Area(n) => format!("the area of {}", d.nets[n].name),
            Owner::Screw(_) => "a screw".into(),
            Owner::Edge => "the edge".into(),
            Owner::Text(_) => "a text".into(),
            Owner::Rules => "the rules".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fault {
    pub code: &'static str,
    /// Which of the rules behind the code. Different ones are not lumped together.
    pub rule: &'static str,
    pub owners: Vec<Owner>,
    /// What is wrong, without place and limit.
    pub text: String,
    pub at: Point,
    pub layer: Option<Layer>,
    /// What was measured and what is demanded, where the rule has a number.
    pub mm: Option<(f64, f64)>,
    pub help: String,
    /// Paths of parts, pins and nets.
    pub subject: Vec<String>,
}

impl Fault {
    /// What is missing, for finding the worst.
    fn lack(&self) -> f64 {
        self.mm.map_or(0.0, |(is, must)| must - is)
    }

    /// Whoever keeps a rule that is finer than the factory can make does nothing wrong. The
    /// rule is the cause, and the only one, of all that follows it.
    fn blame_the_rule(&mut self, asked: &DesignRules, b: &BoardSpec) {
        let must = &b.rules;
        let ring = |r: &DesignRules| (r.via_mm - r.via_drill_mm) / 2.0;
        let (asked, must, words) = match (self.code, self.rule) {
            ("F010", _) => (asked.clearance_mm, must.clearance_mm, format!("clearance {}mm", short(must.clearance_mm))),
            ("F011", _) => (asked.hole_clearance_mm, must.hole_clearance_mm, format!("hole-clearance {}mm", short(must.hole_clearance_mm))),
            ("F012", "copper") => (asked.edge_mm, must.edge_mm, format!("edge {}mm", short(must.edge_mm))),
            ("F013", _) => (asked.hole_to_hole_mm, must.hole_to_hole_mm, format!("hole-to-hole {}mm", short(must.hole_to_hole_mm))),
            ("F014", "track" | "neck") => (asked.track_mm, must.track_mm, format!("track {}mm", short(must.track_mm))),
            ("F014", via) => {
                let words = format!("via {}mm drill {}mm", short(must.via_mm), short(must.via_drill_mm));
                match via {
                    "via" => (asked.via_mm, must.via_mm, words),
                    "via hole" => (asked.via_drill_mm, must.via_drill_mm, words),
                    "via ring" => (ring(asked), ring(must), words),
                    _ => return,
                }
            }
            _ => return,
        };
        if asked < must - EPS_MM && self.mm.is_some_and(|(is, _)| is > asked - EPS_MM) {
            self.owners = vec![Owner::Rules];
            let board = format!("a board {} mm thick with copper of {} um", short(b.thickness_mm), short(b.copper_um));
            self.help = format!("write `{words}` in `rules`: the factory makes nothing finer on {board}");
        }
    }
}

/// So many partners of one culprit are named one by one.
const SEVERAL: usize = 3;
/// Places closer to each other are the same place.
const SAME_PLACE_MM: f64 = 1.5;

/// Whether two faults are at the same place of the same layer.
pub fn same_place(a: &Fault, b: &Fault) -> bool {
    a.layer == b.layer && (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1) < SAME_PLACE_MM
}

#[derive(Default)]
pub struct Faults(Vec<Fault>);

/// Faults with one cause, the worst first.
type Group = Vec<Fault>;
/// Code and rule, and its faults by the two that are in conflict.
type Rule = ((&'static str, &'static str), BTreeMap<Vec<Owner>, Group>);

impl Faults {
    pub fn add(&mut self, f: Fault) {
        self.0.push(f);
    }

    /// `asked` are the rules as they stand in the source; those of `d` can be kept.
    pub fn findings(mut self, d: &Design, asked: &DesignRules) -> Diags {
        self.0.iter_mut().for_each(|f| f.blame_the_rule(asked, &d.board));
        let mut out = Diags::default();
        for groups in by_rule(self.0) {
            for group in blame(groups) {
                out.push(finding(d, group));
            }
        }
        out
    }
}

/// Faults by rule, and in each rule by the two that are in conflict.
fn by_rule(faults: Vec<Fault>) -> Vec<Vec<Group>> {
    let mut rules: Vec<Rule> = Vec::new();
    for mut f in faults {
        f.owners.sort_unstable();
        f.owners.dedup();
        let key = (f.code, f.rule);
        let i = rules.iter().position(|r| r.0 == key).unwrap_or_else(|| {
            rules.push((key, BTreeMap::new()));
            rules.len() - 1
        });
        rules[i].1.entry(f.owners.clone()).or_default().push(f);
    }
    rules.into_iter().map(|(_, groups)| groups.into_values().collect()).collect()
}

/// Whoever is in conflict with many is the cause of all of it.
fn blame(mut groups: Vec<Group>) -> Vec<Group> {
    let mut out = Vec::new();
    loop {
        let mut count: BTreeMap<Owner, usize> = BTreeMap::new();
        groups.iter().filter(|g| g[0].owners.len() > 1).flat_map(|g| &g[0].owners).for_each(|o| *count.entry(*o).or_default() += 1);
        // The first of those with the most.
        let worst = count.into_iter().rev().max_by_key(|(_, n)| *n).filter(|(_, n)| *n > SEVERAL);
        let Some((culprit, _)) = worst else { break };
        let (his, rest) = groups.into_iter().partition(|g: &Group| g[0].owners.len() > 1 && g[0].owners.contains(&culprit));
        groups = rest;
        out.push(his.concat());
    }
    out.extend(groups);
    for g in &mut out {
        g.sort_by(|a, b| b.lack().total_cmp(&a.lack()).then(a.at.0.total_cmp(&b.at.0)).then(a.at.1.total_cmp(&b.at.1)));
    }
    out
}

fn finding(d: &Design, group: Group) -> Diag {
    let worst = &group[0];
    let mut text = format!("{} at {}", worst.text, spot(worst.at, worst.layer));
    if let Some((_, must)) = worst.mm.filter(|m| m.1 > 0.0) {
        text += &format!("; {} mm are needed", short(must));
    }
    let mut places: Vec<&Fault> = Vec::new();
    for f in &group {
        if !places.iter().any(|p| same_place(p, f)) {
            places.push(f);
        }
    }
    // With whom else, and how often.
    let mut others: Vec<String> = group.iter().flat_map(|f| &f.owners).map(|o| o.name(d)).collect();
    others.sort();
    others.dedup();
    others.retain(|o| !worst.owners.iter().any(|w| w.name(d) == *o));
    if !others.is_empty() {
        text += &format!("; the same with {}", list(&others, SEVERAL));
    } else if places.len() > 1 {
        let more = places.len() - 1;
        text += &format!("; the same at {more} more place{}", if more == 1 { "" } else { "s" });
    }
    let mut data = json!({
        "at": worst.at,
        "layer": worst.layer,
        "places": places.iter().map(|f| json!({ "at": f.at, "layer": f.layer, "is_mm": f.mm.map(|m| m.0) })).collect::<Vec<_>>(),
    });
    if let Some((is, must)) = worst.mm {
        data["is_mm"] = json!(is);
        data["must_mm"] = json!(must);
    }
    let mut diag = Diag::error(worst.code, text).data(data);
    if !worst.help.is_empty() {
        diag = diag.help(worst.help.clone());
    }
    for s in group.iter().flat_map(|f| &f.subject) {
        if !diag.subject.contains(s) {
            diag = diag.about(s.clone());
        }
    }
    diag
}

/// `(12.30, 8.75) on the component side`
pub fn spot(p: Point, layer: Option<Layer>) -> String {
    let side = match layer {
        Some(l) => format!(" on {}", side(l)),
        None => String::new(),
    };
    format!("({:.2}, {:.2}){side}", p.0, p.1)
}

pub fn side(l: Layer) -> &'static str {
    match l {
        Layer::Top => "the component side",
        Layer::Bottom => "the solder side",
    }
}

/// Millimetres to a thousandth, without zeros at the end.
pub fn short(mm: f64) -> String {
    let text = format!("{mm:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// `a, b, c and 7 more`
pub fn list(names: &[String], at_most: usize) -> String {
    let shown = if names.len() > at_most + 1 { at_most } else { names.len() };
    let rest = names.len() - shown;
    let shown = &names[..shown];
    match (shown, rest) {
        (all, 1..) => format!("{} and {rest} more", all.join(", ")),
        ([one], _) => one.clone(),
        ([first @ .., last], _) => format!("{} and {last}", first.join(", ")),
        ([], _) => String::new(),
    }
}
