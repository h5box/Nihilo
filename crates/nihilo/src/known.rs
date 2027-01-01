//! What `fab` and `view` find out about a device, stage by stage.

use crate::outside::{Outside, outside};
use crate::pieces::{self, Placed};
use crate::stages::{
    Played, Sound, built, checked_board, currents_of, felt, keep_currents, laid_before, laid_out_early, means, played, said_of_the_file,
};
use crate::weight::{Weight, weight};
use crate::{small, solids, view};
use nihilo_fab::{Bodies, LayoutOptions, Shown};
use nihilo_geom::{place, share};
use nihilo_ir::assembly::AssemblySpec;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lab::faults::FaultsReport;
use nihilo_mech::{Enclosure, Solid, enclosure};
use nihilo_native::{Firmware, Image};
use nihilo_solid::Assembled;
use serde_json::json;

/// Plastic is modelled in cubic millimetres and paid by weight.
pub const MM3_PER_CM3: f64 = 1000.0;

/// What is known so far. A stage that fails leaves a gap.
#[derive(Default)]
pub struct Known {
    pub firmware: Vec<Firmware>,
    /// The simulator.
    pub image: Option<Image>,
    pub runs: Vec<SimReport>,
    /// Large currents that the runs have shown. The rules, KiCad and the report judge what was laid
    /// for them; whatever is kept under the name of the device goes by the source alone.
    pub shown: Shown,
    pub layout: Option<Layout>,
    /// That is no board yet: its parts only stand in rows.
    pub rows: bool,
    pub enclosure: Option<Enclosure>,
    /// All assemblies, also those with the device in them.
    pub assembled: Vec<Assembled>,
    pub outside: Option<Outside>,
    pub weight: Option<Weight>,
    /// What the last of them puts beside the device.
    pub around: view::Beside,
    /// Solids that are not in it.
    pub unseen: Vec<String>,
    pub physics: Option<PhysicsReport>,
    pub cost: Option<CostReport>,
    pub attacks: Option<RedteamReport>,
    /// Those that are made before all others, if there were no more.
    pub first: Option<RedteamReport>,
    /// What broken parts do, where the device promises something for that.
    pub faults: Option<FaultsReport>,
    pub plan: Option<TestPlan>,
    pub jig: Vec<Solid>,
    /// Why there is none.
    pub no_jig: Vec<Diag>,
    pub coverage: Option<Coverage>,
    /// What any stage had to say.
    pub found: Diags,
    /// How many of these whoever waits has heard already.
    pub told: usize,
}

impl Known {
    /// Nothing but whether the device promises something.
    pub fn new(d: &Design) -> Known {
        let mut k = Known::default();
        if d.stories().all(|s| s.expects.is_empty()) {
            let none = if d.stories().next().is_none() { "the device has no scenario" } else { "no scenario expects anything" };
            let help = "write down what the device must do; `nihilo explain language` shows how";
            k.found.push(Diag::error("E040", format!("{none}, so nothing shows that the device works")).help(help));
        }
        k
    }

    /// All scenarios, recorded for the page.
    pub fn simulate(&mut self, s: &Sound, fidelity: Fidelity, w: &mut Watch) {
        self.simulate_those(s, &s.design.stories().collect::<Vec<_>>(), fidelity, w);
    }

    /// The scenarios that somebody can wait for, with coarse tolerances, for a page. What is left out is told.
    pub fn simulate_draft(&mut self, s: &Sound, w: &mut Watch) {
        self.simulate_those(s, &s.design.stories().filter(|sc| !small::too_long(sc)).collect::<Vec<_>>(), Fidelity::Fast, w);
        self.found.0.extend(small::left_out(&s.design));
    }

    fn simulate_those(&mut self, s: &Sound, all: &[&Scenario], fidelity: Fidelity, w: &mut Watch) {
        let d = &s.design;
        if all.is_empty() {
            return;
        }
        let made = built(s, &mut self.found, w);
        if fidelity != Fidelity::Fast {
            let how = if fidelity == Fidelity::Fine { "--fine" } else { "--exact" };
            w.say(format!("playing all scenarios with the finer tolerances of `sim {how}`, except those that this has played before"));
        }
        let Some((firmware, image)) = take(made, &mut self.found) else { return };
        self.firmware = firmware;
        let Played { runs, kept } = played(s, &image, all, fidelity, &view::recording(d), &mut self.found, w);
        if !kept.is_empty() {
            w.say(format!("nothing has changed for {} since an earlier run, so it was not repeated", kept.join(", ")));
        }
        self.runs = runs;
        keep_currents(s, fidelity, &self.runs);
        self.found.extend(nihilo_native::findings(d, &self.runs));
        if fidelity == Fidelity::Fine {
            self.found.extend(means(s, &image, &self.runs, w).unwrap_or_else(|why| why));
        }
        self.image = Some(image);
    }

    /// The board as far as it is known without a wait: laid out before, or else with its parts in rows, see [`nihilo_fab::arranged`].
    /// Says whether it was laid out.
    pub fn glance(&mut self, s: &Sound, o: &LayoutOptions, w: &mut Watch) -> bool {
        if self.in_rows(s, o) {
            return false;
        }
        self.lay_out(s, o, w);
        true
    }

    /// The parts in rows, unless the board was laid out before. Says whether they are.
    pub fn in_rows(&mut self, s: &Sound, o: &LayoutOptions) -> bool {
        let shown = currents_of(&s.project).unwrap_or_default();
        if laid_before(&s.project, &s.design, &shown, o) {
            return false;
        }
        (self.layout, self.rows) = (Some(nihilo_fab::arranged(&s.design)), true);
        self.enclosure = self.layout.as_ref().and_then(|l| take(enclosure(&s.design, l), &mut self.found).flatten());
        // At the least: parts on both sides and holes that are drilled otherwise only add to it.
        self.cost = self.layout.as_ref().map(|l| priced(&s.design, l, &bodies(self.enclosure.as_ref(), &s.solids, &[])));
        true
    }

    /// The board, what is made of plastic, what one device costs, and what the runs mean
    /// for this board.
    pub fn lay_out(&mut self, s: &Sound, o: &LayoutOptions, w: &mut Watch) {
        self.lay_out_early(s, o, w, &mut |_, _| ());
    }

    /// The same. `early` sees what is known so far with each board that is better than the last one, while others are still tried.
    pub fn lay_out_early(&mut self, s: &Sound, o: &LayoutOptions, w: &mut Watch, early: &mut dyn FnMut(&Known, &mut Watch)) {
        self.shown = match self.runs.is_empty() {
            true => currents_of(&s.project).unwrap_or_default(),
            false => shown_by(&s.design, &self.runs),
        };
        self.found.extend(unsaid(&s.design, &self.shown).map(Diags::from).unwrap_or_default());
        self.found.extend(nihilo_fab::silent_ground(&s.design, &self.shown).map(Diags::from).unwrap_or_default());
        let d = &s.design;
        let shown = self.shown.clone();
        let mut see = |l: &Layout, w: &mut Watch| {
            // What is wrong with a board that is not the last one is nobody's business.
            let said = self.found.0.len();
            self.dress(s, l.clone());
            self.found.0.truncate(said);
            early(self, w);
        };
        let laid = laid_out_early(&s.project, d, &shown, o, &s.taken, w, &mut see);
        let laid = take(laid, &mut self.found);
        if laid.is_none() {
            self.undress();
        }
        if let Some(l) = laid {
            w.say("checking the board");
            // By what the source says itself. The rest is judged by the runs, below.
            self.found.extend(checked_board(&s.project, d, &self.shown, &l));
            self.dress(s, l);
            self.found.extend(said_of_the_file(&s.project, d, &self.shown, o, &self.found).map(Diags::from).unwrap_or_default());
        }
        let layout = self.layout.as_ref();
        if let Some(l) = layout {
            let there = Placed { design: d, layout: l, enclosure: self.enclosure.as_ref() };
            self.found.extend(self.outside.as_ref().and_then(|o| o.too_large(d)).map(Diags::from).unwrap_or_default());
            let weight = weight(&there, &s.assemblies, &s.solids, &self.assembled);
            self.found.extend(weight.against(d.limits.mass_g).map(Diags::from).unwrap_or_default());
            self.weight = Some(weight);
            let cost = priced(d, l, &bodies(self.enclosure.as_ref(), &s.solids, &self.assembled));
            self.found.extend(too_dear(d, &cost).map(Diags::from).unwrap_or_default());
            self.cost = Some(cost);
        }
        if self.runs.is_empty() {
            return;
        }
        // How warm it gets takes minutes on a large board, and whoever has to change it need not wait for them.
        tell(&self.found, &mut self.told, w);
        let Some(mut physics) = take(felt(&s.project, d, layout, &self.runs, w).map_err(Diags::from), &mut self.found) else { return };
        physics.said_of_ground = layout.and_then(|l| nihilo_fab::said_of_ground(d, &self.shown, l));
        self.found.extend(nihilo_physics::findings(d, &physics));
        self.physics = Some(physics);
    }

    /// This board, and what stands around it.
    fn dress(&mut self, s: &Sound, l: Layout) {
        let d = &s.design;
        self.rows = false;
        let l = self.layout.insert(l);
        self.enclosure = take(enclosure(d, l), &mut self.found).flatten();
        self.found.extend(self.enclosure.as_ref().map(|e| e.notes.clone()).unwrap_or_default());
        let there = Placed { design: d, layout: l, enclosure: self.enclosure.as_ref() };
        self.assembled = pieces::finished(&s.assemblies, &s.solids, there, &s.diags, &mut self.found);
        self.found.extend(pieces::apart(&s.assemblies, d).map(Diags::from).unwrap_or_default());
        self.around = pieces::around(&self.assembled, &s.solids, &s.assemblies, &there);
        self.unseen = pieces::unseen(&self.assembled, &s.solids);
        self.outside = outside(&there, &self.assembled);
    }

    /// Nothing of a board that was seen before the last one failed.
    fn undress(&mut self) {
        (self.layout, self.enclosure, self.outside) = (None, None, None);
        (self.assembled, self.around, self.unseen) = (Vec::new(), view::Beside::default(), Vec::new());
    }

    /// `found` holds the warnings of `check`, too.
    pub fn scene<'a>(&'a self, d: &'a Design, found: &'a Diags, package: bool) -> view::Scene<'a> {
        view::Scene {
            design: d,
            layout: self.layout.as_ref(),
            rows: self.rows,
            enclosure: self.enclosure.as_ref(),
            around: &self.around,
            unseen: &self.unseen,
            size_mm: self.outside.as_ref().map(|o| o.mm),
            plugged: self.outside.as_ref().and_then(|o| o.plugged.as_ref()),
            runs: &self.runs,
            physics: self.physics.as_ref(),
            cost: self.cost.as_ref(),
            attacks: self.attacks.as_ref(),
            plan: self.plan.as_ref(),
            coverage: self.coverage.as_ref(),
            found,
            package,
        }
    }
}

/// What the runs mean for a board: heat, copper, contacts, edges.
pub fn physics(d: &Design, layout: Option<&Layout>, runs: &[SimReport]) -> PhysicsReport {
    let warmth = || layout.map(|l| nihilo_physics::warmth(d, l, runs)).unwrap_or_default();
    let rails = || layout.map(|l| nihilo_physics::warmed(d, l, runs, nihilo_physics::rails(d, l, runs))).unwrap_or_default();
    let emissions = || layout.map(|l| nihilo_physics::emissions(d, l, runs)).unwrap_or_default();
    let (warmth, (rails, emissions)) = share::both(warmth, || share::both(rails, emissions));
    let nihilo_physics::Warmth { thermal, lasting, endurance, ten_minutes, seldom, winds, calms } = warmth;
    PhysicsReport {
        thermal,
        lasting,
        endurance,
        ten_minutes,
        seldom,
        winds,
        calms,
        rails,
        stated: nihilo_physics::stated(d, runs),
        said_of_ground: None,
        from_nowhere: nihilo_physics::from_nowhere(d, runs),
        shunts: layout.map(|l| nihilo_physics::shunts(d, l, runs)).unwrap_or_default(),
        hot_loops: layout.map(|l| nihilo_physics::hot_loops(d, l, runs)).unwrap_or_default(),
        spacings: layout.map(|l| nihilo_physics::spacings(d, l, runs)).unwrap_or_default(),
        contacts: nihilo_physics::contacts(d, runs),
        edges: nihilo_physics::edges(d, runs),
        emissions,
    }
}

/// Currents that runs have shown, by the rules of the physics.
pub fn shown_by(d: &Design, runs: &[SimReport]) -> Shown {
    Shown::by(d, runs)
}

/// The name that a line `net ..` has to have for this net, and what else has to be written: a net that nobody declared is called after
/// one of its pins, `buck.SW`, and one inside a module after the module, `drv.VDS`. Neither is a name in the source.
fn named(d: &Design, net: NetId) -> (String, String) {
    let n = &d.nets[net];
    let Some((within, own)) = n.name.rsplit_once('.') else { return (n.name.clone(), String::new()) };
    let part_of = |path: &str| d.parts.iter().any(|p| p.path == path);
    let module = |path: &str| d.parts.iter().any(|p| p.path.strip_prefix(path).is_some_and(|rest| rest.starts_with('.')));
    if !part_of(within) && module(within) {
        return (own.to_string(), format!(" where the module of `{within}` declares it"));
    }
    let Some(pin) = n.pins.iter().find(|p| d.pin_path(**p) == n.name).or(n.pins.first()) else { return (n.name.clone(), String::new()) };
    let whole = d.pin_path(*pin);
    let (path, of) = whole.rsplit_once('.').unwrap_or((&whole, ""));
    let (inside, part) = path.rsplit_once('.').map_or(("", path), |(inside, part)| (inside, part));
    let taken = |name: &str| {
        let whole = if inside.is_empty() { name.to_string() } else { format!("{inside}.{name}") };
        d.nets.iter().any(|n| n.name == whole) || d.parts.iter().any(|p| p.path == whole)
    };
    let is_name = of.starts_with(|c: char| c.is_ascii_alphabetic()) && of.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let name =
        if is_name && !taken(of) { of.to_string() } else { format!("{part}_{of}").replace(|c: char| !c.is_ascii_alphanumeric(), "_") };
    let place = if inside.is_empty() { String::new() } else { format!(" in the module of `{inside}`") };
    let how = format!(" and `{part}.{of} -- {name}`{place}");
    (name, how)
}

/// What the runs know better than the source, with the line that says it.
fn unsaid(d: &Design, shown: &Shown) -> Option<Diag> {
    let say = |&(net, amps): &(NetId, f64)| {
        let n = &d.nets[net];
        let volts = match (n.kind, n.volts) {
            (NetKind::Power, Some(v)) => {
                let to = n.class.varies_to_volts.map_or(String::new(), |to| format!("..{}", format_si(to, Unit::Volt)));
                format!(" {}{to}", format_si(v, Unit::Volt))
            }
            _ => String::new(),
        };
        let (name, how) = named(d, net);
        format!("`net {name}{volts} amps {}`{how}", format_si(amps, Unit::Ampere))
    };
    let lines: Vec<String> = shown.nets.iter().map(say).collect();
    let first = shown.nets.first()?;
    let text = match lines.len() {
        1 => format!(
            "{} needs copper for {} by the scenarios, and the source does not say so",
            d.nets[first.0].name,
            format_si(first.1, Unit::Ampere)
        ),
        n => format!("{n} nets need more copper by the scenarios than the source says"),
    };
    let help = format!("the board has room for it. Whoever knows of more writes it down: {}", lines.join(", "));
    let nets: Vec<_> = shown.nets.iter().map(|(n, amps)| json!({ "net": d.nets[*n].name, "amps": amps })).collect();
    let about = shown.nets.iter().fold(Diag::note("F031", text), |x, (n, _)| x.about(d.nets[*n].name.clone()));
    Some(about.help(help).data(json!(nets)))
}

/// Says at once what stands in the answer when all is done, each only once.
pub fn tell(found: &Diags, told: &mut usize, w: &mut Watch) {
    found.0[*told..].iter().filter(|x| x.severity > Severity::Note).for_each(|x| w.say(x.headline()));
    *told = found.0.len();
}

pub fn take<T>(r: Result<T, Diags>, found: &mut Diags) -> Option<T> {
    r.map_err(|diags| found.extend(diags)).ok()
}

/// What one device has besides its boards and parts.
pub fn bodies(e: Option<&Enclosure>, solids: &[solids::Made], together: &[Assembled]) -> Bodies {
    let case_cm3 = e.into_iter().flat_map(Enclosure::printed).map(Solid::volume).sum::<f64>() / MM3_PER_CM3;
    Bodies { case_cm3, solids: solids::bodies(solids, together) }
}

/// The price of one device at the quantity to order, and at that for which the limit is meant.
fn priced(d: &Design, l: &Layout, bodies: &Bodies) -> CostReport {
    let mut cost = nihilo_fab::cost(d, l, bodies, d.limits.quantity);
    let judged = d.limits.cost_usd.map(|_| d.limits.judged_pieces()).filter(|n| *n != cost.quantity);
    cost.judged = judged.map(|n| (n, nihilo_fab::cost(d, l, bodies, n).total_usd));
    cost
}

/// What the source alone makes too large or too dear, or does not let into its place, wherever the other parts come to stand.
/// What is in `said` is not told again.
pub fn beforehand(d: &Design, assemblies: &[AssemblySpec], all: &[solids::Made], said: &Diags) -> Diags {
    let mut found = Diags::default();
    let at = |(part, _)| Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    // No part stands over an edge, and the assembler has one side to fit.
    let least = Layout { placements: d.real_parts().map(at).collect(), ..Layout::default() };
    if pieces::has_device(assemblies) {
        let placements: Vec<Placement> = d.real_parts().filter_map(|(part, _)| place::fixed(d, part)).collect();
        let complete = placements.len() == least.placements.len() && d.enclosure.is_none();
        let sure = Layout { placements, ..Layout::default() };
        // How large a case gets the places of the parts decide: it is left out, and the board that it goes around is not.
        let there = Placed { design: d, layout: &sure, enclosure: None };
        let (together, mut wrong) = pieces::put_together(assemblies, all, Some(d), Some(there));
        // What is in the way stays there whatever else comes. A thread may be in a part whose place is open. The rest is said
        // when the board is laid out.
        let stays = |x: &Diag| x.is_error() && (x.code == "M009" || x.code == "M010" && (complete || x.data["no_thread"] != json!(true)));
        wrong.0.retain(|x| stays(x) && !said.0.contains(x));
        found.extend(wrong);
        let large = outside(&there, &together).filter(|_| d.limits.size_mm.is_some()).and_then(|o| o.too_large(d));
        found.extend(large.map(|x| Diag { message: format!("at the very least {}", x.message), ..x }).map(Diags::from).unwrap_or_default());
    }
    let pieces = d.limits.judged_pieces().max(1);
    let parts_usd = || d.bom(pieces).iter().filter_map(|l| l.usd).sum::<f64>() / f64::from(pieces);
    // What the parts alone cost C043 has told.
    if d.limits.cost_usd.is_some_and(|limit| parts_usd() <= limit) {
        // The case weighs less the more is cut out of it: it is left out.
        let dear = too_dear(d, &priced(d, &least, &bodies(None, all, &[])));
        found.extend(dear.map(|x| Diag { message: format!("at the very least {}", x.message), ..x }).map(Diags::from).unwrap_or_default());
    }
    found
}

fn too_dear(d: &Design, cost: &CostReport) -> Option<Diag> {
    let (pieces, usd) = cost.judged.unwrap_or((cost.quantity, cost.total_usd));
    let limit = d.limits.cost_usd.filter(|l| usd > *l)?;
    let text = format!("one device costs {usd:.2} USD at {pieces} pieces; `limits` allows {limit:.2}");
    let mut items: Vec<(f64, String)> = cost.extras.iter().map(|x| (x.usd, x.what.clone())).collect();
    items.push((cost.parts_usd, "parts".into()));
    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    let largest: Vec<String> = items.iter().take(3).map(|(usd, what)| format!("{what} {usd:.2}")).collect();
    let help = format!(
        "the largest items are {} at {} pieces; more pieces share the cost of setting up. If the limit is meant for a series say so: `cost {limit}USD from 100`",
        largest.join(", "),
        cost.quantity
    );
    Some(Diag::error("F030", text).help(help).data(json!({ "usd": usd, "pieces": pieces, "limit": limit })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// What the note says can be written as it stands, and does what the note says. The same name in two parts makes two nets.
    #[test]
    fn a_net_without_a_name_gets_one() {
        let source = "module Half {\n port a 5V\n port b ground\n net IN\n a -- r: Res(10) -- IN -- r2: Res(10) -- s: Res(10) -- b\n}\n\
                      device Lamp {\n net V 5V\n net GND ground\n V -- r: Res(10) -- s: Res(10) -- t: Res(10) -- GND\n h: Half\n V -- h.a\n GND -- h.b\n}\n";
        let read = |text: &str| {
            let mut project = Project::detached();
            project.overlay.insert("hw/main.nhl".into(), text.into());
            let c = compile(&project);
            assert!(!c.diags.has_errors(), "{text}\n{:#?}", c.diags.0);
            c.design.unwrap()
        };
        let d = read(source);
        let bare: Vec<NetId> = (0..d.nets.len()).filter(|n| d.nets[*n].name.contains('.')).collect();
        assert!(bare.len() >= 4, "{:?}", d.nets);
        for net in bare {
            let help = unsaid(&d, &Shown { nets: vec![(net, 0.7)], ..Shown::default() }).unwrap().help.unwrap();
            let lines: Vec<&str> = help.split('`').skip(1).step_by(2).collect();
            let inside = help.contains("module of `h`");
            assert_eq!(inside, d.nets[net].name.starts_with("h."), "{help}");
            let begin = if inside { " port b ground\n" } else { " net GND ground\n" };
            let mut text = source.to_string();
            if lines[0].starts_with("net IN ") {
                text = text.replace(" net IN\n", &format!(" {}\n", lines[0]));
            } else {
                text = text.replace(begin, &format!("{begin} {}\n", lines[0]));
                let last = if inside { " -- b\n" } else { " -- h.b\n" };
                text = text.replace(last, &format!("{last} {}\n", lines[1]));
            }
            let again = read(&text);
            let same = again.nets.iter().find(|n| n.pins == d.nets[net].pins).unwrap_or_else(|| panic!("{help}\n{text}"));
            assert_eq!(same.class.amps, Some(0.7), "{help}\n{text}");
        }
    }

    /// The limit of the example is meant for a hundred. Five of them cost more each, and are
    /// refused unless the source says for how many it is meant.
    #[test]
    fn a_limit_for_a_series_lets_five_be_ordered() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let mut d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let l = nihilo_fab::layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap();
        assert!(too_dear(&d, &priced(&d, &l, &Bodies::default())).is_none());
        d.limits.quantity = 5;
        let told = too_dear(&d, &priced(&d, &l, &Bodies::default())).expect("five are dearer");
        assert!(told.help.unwrap().ends_with("`cost 8USD from 100`"));
        d.limits.cost_pieces = Some(100);
        let cost = priced(&d, &l, &Bodies::default());
        let hundred = nihilo_fab::cost(&d, &l, &Bodies::default(), 100).total_usd;
        assert_eq!((cost.quantity, cost.judged), (5, Some((100, hundred))));
        assert!(too_dear(&d, &cost).is_none());
        // And one that is too low for a hundred is still too low.
        d.limits.cost_usd = Some(hundred - 0.01);
        assert_eq!(too_dear(&d, &cost).unwrap().data["pieces"], 100);
    }
}
