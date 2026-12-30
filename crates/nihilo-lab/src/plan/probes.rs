//! Where spring contacts can touch the board.

use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_mech::{jig, obstacle};

/// A place that takes a contact.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    net: NetId,
    at_mm: (f64, f64),
    below: bool,
    /// Made for it, rather than the end of a lead.
    test_point: bool,
    /// How far a whole lead stands out of the board. What stands out far is cut by hand,
    /// and nobody knows where: a contact set for the end of it may not reach what is left.
    lead_mm: f64,
    /// What keeps a contact away, and what would help.
    blocked: Option<(String, String)>,
}

/// All places of a board.
#[derive(Default)]
pub struct Places {
    all: Vec<Place>,
    /// The source wants the contacts on the component side.
    rather_above: bool,
}

impl Places {
    /// Test points, bare copper, and round plated holes from the side the part does not cover.
    pub fn of(d: &Design, l: &Layout) -> Places {
        let mut all = Vec::new();
        for p in &l.placements {
            let test_point = d.def(p.part).class == PartClass::TestPoint;
            let lead_mm = if test_point { 0.0 } else { (d.body(p.part).leads_mm - d.board.thickness_mm).max(0.0) };
            for pad in &d.footprint(p.part).pads {
                let Some(net) = d.pad_net(p.part, pad) else { continue };
                let round = pad.kind == PadKind::Tht && pad.drill.is_some_and(|(w, h)| w == h);
                let on_top = p.face == Face::Top;
                let below = match pad.kind {
                    PadKind::Smd if test_point => !on_top,
                    PadKind::Tht if round => on_top,
                    _ => continue,
                };
                let at_mm = p.apply((pad.x, pad.y));
                let blocked = obstacle(d, l, &Probe { name: "the contact".into(), net, at_mm, from_below: below });
                all.push(Place { net, at_mm, below, test_point, lead_mm, blocked });
            }
        }
        for s in &l.spots {
            let (net, at_mm, below) = (s.net, (s.x_mm, s.y_mm), s.face == Face::Bottom);
            let blocked = obstacle(d, l, &Probe { name: "the contact".into(), net, at_mm, from_below: below });
            all.push(Place { net, at_mm, below, test_point: true, lead_mm: 0.0, blocked });
        }
        Places { all, rather_above: touches_top(d) }
    }

    /// Closes those with which no jig can be made, although nothing stands beside them: two walls meet there, or a plug passes. The
    /// net gets a contact elsewhere, or none if it can do without. What is in `first` keeps its last place: a test without it is
    /// worth less than one without a jig.
    pub fn settle(&mut self, d: &Design, l: &Layout, nets: &[NetId], first: &[NetId]) {
        let refused = |probes: Vec<Probe>| refused(d, l, probes);
        let mut probes = probes(self, nets, first);
        let mut why = refused(probes.clone());
        while !why.is_empty() {
            let spared = |p: &Probe| {
                let mut open = self.all.iter().filter(|o| o.net == p.net && o.blocked.is_none());
                !first.contains(&p.net) || open.nth(1).is_some()
            };
            // The one without which least is wrong.
            let without = |k: usize| probes.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, p)| p.clone()).collect();
            let trials = (0..probes.len()).filter(|k| spared(&probes[*k])).map(|k| (refused(without(k)).len(), k));
            let Some((_, k)) = trials.min().filter(|(left, _)| *left < why.len()) else { return };
            let (bad, text) = (&probes[k], why[0].message.clone());
            let Some(place) = self.all.iter_mut().find(|o| (o.net, o.at_mm, o.below) == (bad.net, bad.at_mm, bad.from_below)) else {
                return;
            };
            place.blocked = Some((format!("with it no jig can be made: {text}"), "move its test point".into()));
            probes = self::probes(self, nets, first);
            why = refused(probes.clone());
        }
    }
}

/// Why no jig can be made for these contacts.
fn refused(d: &Design, l: &Layout, probes: Vec<Probe>) -> Vec<Diag> {
    jig(d, l, &TestPlan { probes, ..TestPlan::default() }).err().map_or(Vec::new(), |e| e.0)
}

/// One contact for each net that has a place for it, in the order of `nets`. All
/// stand on one side if they can: on the one that the source says, unless only the other
/// reaches them all. Where two are in each other's way the one named earlier in `first` wins.
pub fn probes(all: &Places, nets: &[NetId], first: &[NetId]) -> Vec<Probe> {
    let places: Vec<&Place> = all.all.iter().filter(|p| p.blocked.is_none()).collect();
    let from = |sides: &[bool]| {
        let mut chosen: Vec<Place> = Vec::new();
        let mut order: Vec<NetId> = nets.to_vec();
        // Those with the fewest places choose first.
        let count = |n: &NetId| places.iter().filter(|p| p.net == *n && sides.contains(&p.below)).count();
        order.sort_by_key(|n| (count(n), first.iter().position(|f| f == n).unwrap_or(first.len())));
        for net in order {
            let free = |p: &&&Place| chosen.iter().all(|c| c.below != p.below || distance(c.at_mm, p.at_mm) >= CONTACTS_APART_MM);
            let open = places.iter().filter(|p| p.net == net && sides.contains(&p.below)).filter(free);
            let rank = |p: &Place| (sides[0] == p.below, p.test_point);
            if let Some(best) = open.max_by(|a, b| rank(a).cmp(&rank(b)).then(b.lead_mm.total_cmp(&a.lead_mm))) {
                chosen.push((*best).clone());
            }
        }
        chosen
    };
    let side = !all.rather_above;
    let plans = [from(&[side]), from(&[!side]), from(&[side, !side])];
    let most = plans.iter().map(Vec::len).max().unwrap_or(0);
    let Some(chosen) = plans.into_iter().find(|c| c.len() == most) else { return Vec::new() };
    let of = |net: &NetId| chosen.iter().find(|p| p.net == *net);
    let named = nets.iter().filter_map(of).enumerate();
    named.map(|(i, p)| Probe { name: format!("P{}", i + 1), net: p.net, at_mm: p.at_mm, from_below: p.below }).collect()
}

/// Nets that have a place for a contact, ground first, then supplies. For those where
/// something is in the way everywhere, the others are what that is and what would help.
pub fn reachable(d: &Design, all: &Places) -> (Vec<NetId>, Vec<(NetId, String, String)>) {
    let of = |net: NetId| all.all.iter().filter(move |p| p.net == net);
    let mut nets: Vec<NetId> = (0..d.nets.len()).filter(|n| of(*n).next().is_some()).collect();
    nets.sort_by_key(|n| (d.nets[*n].kind as usize, *n));
    let (open, closed): (Vec<NetId>, Vec<NetId>) = nets.into_iter().partition(|n| of(*n).any(|p| p.blocked.is_none()));
    let why = |net: NetId| of(net).find_map(|p| p.blocked.clone()).map(|(what, help)| (net, what, help));
    (open, closed.into_iter().filter_map(why).collect())
}

/// The contacts for `used`, some of the `nets` that have one each when all of them
/// are in use.
pub fn some(d: &Design, l: &Layout, all: &Places, nets: &[NetId], used: &[NetId], first: &[NetId]) -> Vec<Probe> {
    let own = probes(all, used, first);
    if own.len() == used.len() && refused(d, l, own.clone()).is_empty() {
        return own;
    }
    // Where there is hardly room the search may do better with more to choose from, and those places have been tried in a jig.
    let shared = probes(all, nets, first).into_iter().filter(|p| used.contains(&p.net)).enumerate();
    let shared: Vec<Probe> = shared.map(|(i, p)| Probe { name: format!("P{}", i + 1), ..p }).collect();
    if shared.len() < own.len() { own } else { shared }
}

/// A jig that touches the board from above and from below is dearer and slower to
/// load. Often one test point is the only reason.
pub fn both_sides(d: &Design, l: &Layout, probes: &[Probe]) -> Option<Diag> {
    let wrong = touches_top(d);
    let others: Vec<&Probe> = probes.iter().filter(|p| p.from_below == wrong).collect();
    if others.is_empty() || others.len() == probes.len() {
        return None;
    }
    let names: Vec<&str> = others.iter().map(|p| d.nets[p.net].name.as_str()).collect();
    let face = if wrong { Face::Bottom } else { Face::Top };
    let is_there = |r: &PinRef| d.def(r.part).class == PartClass::TestPoint && l.placement(r.part).is_some_and(|p| p.face == face);
    let point = others.iter().find_map(|p| d.pins_on(p.net).map(|(r, _)| r).find(is_there)).map(|r| &d.parts[r.part].path);
    let help = match point {
        Some(path) if wrong => format!("without `bottom` {path} stands on the component side, where the others are"),
        Some(path) => format!("`place {path} bottom` puts the test point on the solder side, where the others are"),
        None => format!("a test point for it on the {} brings all contacts to one side", own_point(d, "tp.P -- NET")),
    };
    let only = if wrong { "solder" } else { "component" };
    let text = format!("the jig has to touch the board from both sides: only the {only} side offers a contact on {}", names.join(", "));
    Some(Diag::note("Q009", text).help(help))
}

/// Whether the source wants the contacts on the component side.
fn touches_top(d: &Design) -> bool {
    d.board.spots == Some(Face::Top)
}

/// The side that the jig touches, and in brackets what puts a test point there.
pub fn own_point(d: &Design, wired: &str) -> String {
    if touches_top(d) {
        format!("component side (`tp: TestPoint` and `{wired}`)")
    } else {
        format!("solder side (`tp: TestPoint`, `{wired}` and `place tp bottom`)")
    }
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot_(a.1 - b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    const BOARD: &str = "use passive\nuse connector/header\ndevice Board {\n net V 5V\n net GND ground\n net A\n net B\n \
         plug: Header4\n plug.P1 -- V\n plug.P2 -- GND\n plug.P3 -- A\n plug.P4 -- GND\n B -- r: Res(1k) -- GND\n \
         tpa: TestPoint\n tpa.P -- A\n tpb: TestPoint\n tpb.P -- B\n board { size 40mm x 20mm; test-points none }\n}\n";

    /// A header at (10, 10), turned by 90°, and two test points, each with its side.
    fn board(plug: Face, tpa: (f64, f64), tpb: (f64, f64), points: Face) -> (Design, Layout) {
        let mut p = Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), BOARD.into());
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let at =
            |path: &str, (x_mm, y_mm), rot_deg, layer| Placement { part: d.part_by_path(path).unwrap(), x_mm, y_mm, rot_deg, face: layer };
        let placements = vec![at("plug", (10.0, 10.0), 90.0, plug), at("tpa", tpa, 0.0, points), at("tpb", tpb, 0.0, points)];
        (d, Layout { placements, ..Layout::default() })
    }

    /// Net, place and side of the contacts for it.
    fn contacts(plug: Face, tpa: (f64, f64), tpb: (f64, f64), points: Face) -> Vec<(String, (f64, f64), bool)> {
        let (d, l) = board(plug, tpa, tpb, points);
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let one = |p: Probe| (d.nets[p.net].name.clone(), (round(p.at_mm.0), round(p.at_mm.1)), p.from_below);
        probes(&Places::of(&d, &l), &reachable(&d, &Places::of(&d, &l)).0, &[]).into_iter().map(one).collect()
    }

    /// Pins of the header stand 3.81, 1.27, -1.27 and -3.81 mm from its middle.
    #[test]
    fn contacts_stand_where_the_copper_is() {
        let on = |net: &str, x: f64, y: f64, below: bool| (net.to_string(), (x, y), below);
        let (tpa, tpb) = ((20.0, 5.0), (25.0, 5.0));
        let ground = on("GND", 13.81, 10.0, true);
        assert_eq!(
            contacts(Face::Top, tpa, tpb, Face::Bottom),
            [ground.clone(), on("V", 6.19, 10.0, true), on("A", 20.0, 5.0, true), on("B", 25.0, 5.0, true)],
            "all from below"
        );
        assert_eq!(
            contacts(Face::Bottom, tpa, tpb, Face::Top),
            [on("GND", 13.81, 10.0, false), on("V", 6.19, 10.0, false), on("A", 20.0, 5.0, false), on("B", 25.0, 5.0, false)],
            "all from above, for there is no contact below"
        );
        // Only the upper side has a contact for B, and only the lower one for V.
        assert_eq!(
            contacts(Face::Top, tpa, tpb, Face::Top),
            [ground.clone(), on("V", 6.19, 10.0, true), on("A", 11.27, 10.0, true), on("B", 25.0, 5.0, false)],
            "from both sides"
        );
        // Two contacts do not fit 2 mm from each other, and A has another place.
        assert_eq!(
            contacts(Face::Top, tpa, (22.0, 5.0), Face::Bottom),
            [ground, on("V", 6.19, 10.0, true), on("A", 11.27, 10.0, true), on("B", 22.0, 5.0, true)],
            "too close"
        );
    }

    /// Whoever solders the display cuts its long leads somewhere, and a contact that waits for
    /// the end of a whole one does not reach a short one. Those of the header stay as they are.
    #[test]
    fn contacts_keep_off_leads_that_are_cut() {
        let source = BOARD.replace("use passive\n", "use passive\nuse display/oled-096\n").replace(
            " board { size 40mm x 20mm; test-points none }",
            " oled: Oled096\n oled.VCC -- V\n oled.GND -- GND\n oled.SCL -- A\n oled.SDA -- B\n board { size 50mm x 50mm; test-points none }",
        );
        let mut p = Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), source);
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let part = |path: &str| d.part_by_path(path).unwrap();
        let at = |path: &str, (x_mm, y_mm), rot_deg| Placement { part: part(path), x_mm, y_mm, rot_deg, face: Face::Top };
        let (plug, oled) = (at("plug", (10.0, 5.0), 90.0), at("oled", (25.0, 25.0), 0.0));
        // Whichever of them comes first.
        for placements in [vec![plug, oled], vec![oled, plug]] {
            let l = Layout { placements, ..Layout::default() };
            let (nets, _) = reachable(&d, &Places::of(&d, &l));
            let own = |p: &Probe, by: &Placement| d.footprint(by.part).pads.iter().any(|x| distance(by.apply((x.x, x.y)), p.at_mm) < 0.01);
            let on: Vec<(&str, bool, bool)> = probes(&Places::of(&d, &l), &nets, &[])
                .iter()
                .map(|p| (d.nets[p.net].name.as_str(), own(p, &plug), own(p, &oled)))
                .collect();
            assert_eq!(on, [("GND", true, false), ("V", true, false), ("A", true, false), ("B", false, true)]);
        }
    }

    /// Nothing stands beside a contact at 12.5 mm 1 mm, and yet the wall between it and the gap at the edge cannot be printed.
    #[test]
    fn one_contact_does_not_cost_the_jig() {
        let bad = (12.5, 1.0);
        let of = |tpa, tpb, first: &[&str]| {
            let (d, mut l) = board(Face::Top, tpa, tpb, Face::Bottom);
            let r = Placement { part: d.part_by_path("r").unwrap(), x_mm: 33.0, y_mm: 15.0, rot_deg: 0.0, face: Face::Top };
            l.placements.push(r);
            l.placements.sort_by_key(|p| p.part);
            let first: Vec<NetId> = first.iter().map(|n| d.net_by_name(n).unwrap()).collect();
            let mut all = Places::of(&d, &l);
            let nets = reachable(&d, &all).0;
            assert!(!refused(&d, &l, probes(&all, &nets, &first)).is_empty(), "what is tried here has to be in the way");
            all.settle(&d, &l, &nets, &first);
            let (open, closed) = reachable(&d, &all);
            let chosen = some(&d, &l, &all, &open, &open, &first);
            let held = refused(&d, &l, chosen.clone()).is_empty();
            let touched: Vec<String> = chosen.iter().map(|p| d.nets[p.net].name.clone()).collect();
            let on = chosen.iter().find(|p| d.nets[p.net].name == "A").map(|p| (p.at_mm.0 * 100.0).round() / 100.0);
            (held, touched, on, closed.into_iter().map(|c| c.1).collect::<Vec<_>>())
        };
        // A has a pin of the header as well.
        let (held, touched, on, closed) = of(bad, (25.0, 5.0), &[]);
        assert_eq!((held, touched.join(" "), on, closed), (true, "GND V A B".into(), Some(11.27), vec![]));
        // B has nothing else: it is not touched, and that is told.
        let (held, touched, _, closed) = of((20.0, 5.0), bad, &[]);
        assert_eq!((held, touched.join(" ")), (true, "GND V A".into()));
        assert!(closed.len() == 1 && closed[0].starts_with("with it no jig can be made: the jig-bed is thinner than"), "{closed:?}");
        // Without what matters most the test is worth less than the jig.
        let (held, touched, ..) = of((20.0, 5.0), bad, &["B"]);
        assert_eq!((held, touched.join(" ")), (false, "GND V A B".into()));
    }

    #[test]
    fn a_jig_with_two_plates_is_mentioned() {
        let of = |plug: Face, points: Face| {
            let (d, l) = board(plug, (20.0, 5.0), (30.0, 5.0), points);
            both_sides(&d, &l, &probes(&Places::of(&d, &l), &reachable(&d, &Places::of(&d, &l)).0, &[]))
        };
        assert_eq!(of(Face::Top, Face::Bottom), None);
        assert_eq!(of(Face::Bottom, Face::Top), None);
        // The header is touched from below, its fourth signal only at a test point above.
        let note = of(Face::Top, Face::Top).unwrap();
        assert!(note.code == "Q009" && note.message.ends_with("a contact on B"), "{note:?}");
        assert!(note.help.unwrap().starts_with("`place tpb bottom`"));
    }

    /// The header shows its pins below, and only a test point above gets to B.
    #[test]
    fn contacts_stand_on_the_side_that_the_source_says() {
        let of = |spots: Option<Face>, plug: Face| {
            let (mut d, l) = board(plug, (20.0, 5.0), (30.0, 5.0), Face::Top);
            d.board.spots = spots;
            let all = Places::of(&d, &l);
            let probes = probes(&all, &reachable(&d, &all).0, &[]);
            let above: Vec<&str> = probes.iter().filter(|p| !p.from_below).map(|p| d.nets[p.net].name.as_str()).collect();
            (above.join(" "), both_sides(&d, &l, &probes).map(|n| (n.message, n.help.unwrap())))
        };
        // A has a contact on either side, and is touched where the source wants it.
        assert_eq!(of(None, Face::Top).0, "B");
        let (above, note) = of(Some(Face::Top), Face::Top);
        assert_eq!(above, "A B");
        let (what, help) = note.unwrap();
        assert!(what.ends_with("only the solder side offers a contact on GND, V"), "{what}");
        assert_eq!(help, "a test point for it on the component side (`tp: TestPoint` and `tp.P -- NET`) brings all contacts to one side");
        assert_eq!(of(Some(Face::Top), Face::Bottom), ("GND V A B".into(), None));
    }

    #[test]
    fn a_net_without_room_for_a_contact_is_named() {
        let of = |tpb: (f64, f64)| {
            let (d, l) = board(Face::Top, (20.0, 5.0), tpb, Face::Bottom);
            let mut notes = Vec::new();
            let nets = super::super::wires::wires(&d, &l, &[], &mut notes).nets;
            let nets: Vec<&str> = nets.iter().map(|n| d.nets[*n].name.as_str()).collect();
            assert_eq!(nets, ["GND", "V", "A"], "{tpb:?}: {notes:?}");
            let note = notes.into_iter().find(|n| n.code == "Q008").expect("a note about the contact");
            (note.message, note.help.expect("something that helps"))
        };
        // 2 mm from the only place of V, and at the very edge.
        let text = "no room for a contact on B: it would stand less than 2.4 mm from another";
        assert_eq!(of((6.19, 8.0)), (text.into(), "move its test point".into()));
        let text = "no contact gets to B: the contact at 30.0 mm 0.5 mm is not on the board, or right at its edge";
        assert_eq!(of((30.0, 0.5)).0, text);
        // Beside a lead of the header.
        let (text, help) = of((8.2, 9.0));
        assert!(text.starts_with("no contact gets to B: the contact is right beside plug"), "{text}");
        assert!(help.starts_with("move tpb "), "{help}");
        // Those that matter most come first.
        let (d, l) = board(Face::Top, (20.0, 5.0), (6.19, 8.0), Face::Bottom);
        let b = d.net_by_name("B").unwrap();
        let of = |first: &[NetId]| probes(&Places::of(&d, &l), &reachable(&d, &Places::of(&d, &l)).0, first).iter().any(|p| p.net == b);
        assert!(!of(&[]) && of(&[b]));
    }
}
