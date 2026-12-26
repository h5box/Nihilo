//! What `fab` and `view` find out about a device, stage by stage.

use crate::outside::{Outside, outside};
use crate::pieces::{self, Placed};
use crate::stages::{Played, Sound, built, currents_of, keep_currents, laid_out, means, played};
use crate::weight::{Weight, weight};
use crate::{solids, view};
use nihilo_fab::{Bodies, LayoutOptions, Shown};
use nihilo_ir::assembly::AssemblySpec;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lab::faults::FaultsReport;
use nihilo_mech::{Enclosure, Solid, enclosure};
use nihilo_native::{Firmware, Image};
use nihilo_solid::Assembled;
use serde_json::json;

/// Long enough for the copper of a board to get warm, and as long as devices are tried under load.
const TEN_MINUTES: f64 = 600.0;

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
    pub enclosure: Option<Enclosure>,
    /// All assemblies, also those with the device in them.
    pub assembled: Vec<Assembled>,
    pub outside: Option<Outside>,
    pub weight: Option<Weight>,
    /// What the last of them puts beside the device.
    pub around: Vec<view::Around>,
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
}

impl Known {
    /// Nothing but whether the device promises something.
    pub fn new(d: &Design) -> Known {
        let mut k = Known::default();
        if d.scenarios.iter().all(|s| s.expects.is_empty()) {
            let none = if d.scenarios.is_empty() { "the device has no scenario" } else { "no scenario expects anything" };
            let help = "write down what the device must do; `nihilo explain language` shows how";
            k.found.push(Diag::error("E040", format!("{none}, so nothing shows that the device works")).help(help));
        }
        k
    }

    /// All scenarios, recorded for the page.
    pub fn simulate(&mut self, s: &Sound, fidelity: Fidelity, w: &mut Watch) {
        let d = &s.design;
        if d.scenarios.is_empty() {
            return;
        }
        let made = built(s, &mut self.found, w);
        if fidelity != Fidelity::Fast {
            let how = if fidelity == Fidelity::Fine { "--fine" } else { "--exact" };
            w.say(format!("playing all scenarios with the finer tolerances of `sim {how}`, except those that this has played before"));
        }
        let Some((firmware, image)) = take(made, &mut self.found) else { return };
        self.firmware = firmware;
        let all: Vec<&Scenario> = d.scenarios.iter().collect();
        let Played { runs, kept } = played(s, &image, &all, fidelity, &view::recording(d), &mut self.found, w);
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

    /// The board, what is made of plastic, what one device costs, and what the runs mean
    /// for this board.
    pub fn lay_out(&mut self, s: &Sound, o: &LayoutOptions, w: &mut Watch) {
        self.shown = match self.runs.is_empty() {
            true => currents_of(&s.project).unwrap_or_default(),
            false => shown_by(&s.design, &self.runs),
        };
        self.found.extend(unsaid(&s.design, &self.shown).map(Diags::from).unwrap_or_default());
        let d = &s.design;
        self.layout = take(laid_out(&s.project, d, &self.shown, o, &s.taken, w), &mut self.found);
        let layout = self.layout.as_ref();
        if let Some(l) = layout {
            w.say("checking the board");
            self.found.extend(nihilo_fab::drc(&self.shown.stated(d), l));
            // What the source says itself. The rest is judged by the runs, below.
            self.found.extend(nihilo_fab::remarks(d, l));
            self.enclosure = take(enclosure(d, l), &mut self.found).flatten();
            self.found.extend(self.enclosure.as_ref().map(|e| e.notes.clone()).unwrap_or_default());
            let there = Placed { design: d, layout: l, enclosure: self.enclosure.as_ref() };
            self.assembled = pieces::finished(&s.assemblies, &s.solids, there, &s.diags, &mut self.found);
            self.found.extend(pieces::apart(&s.assemblies, d).map(Diags::from).unwrap_or_default());
            self.around = pieces::around(&self.assembled, &s.solids);
            self.unseen = pieces::unseen(&self.assembled, &s.solids);
            self.outside = outside(&there, &self.assembled);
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
        let physics = physics(d, layout, &self.runs);
        self.found.extend(nihilo_physics::findings(d, &physics));
        self.physics = Some(physics);
    }

    /// `found` holds the warnings of `check`, too.
    pub fn scene<'a>(&'a self, d: &'a Design, found: &'a Diags, package: bool) -> view::Scene<'a> {
        view::Scene {
            design: d,
            layout: self.layout.as_ref(),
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
    let copper = |lasting| layout.map(|l| nihilo_physics::copper_heat(d, l, runs, lasting)).unwrap_or_default();
    let (usual, late) = (copper(false), copper(true));
    let all = |c: &[nihilo_physics::CopperHeat]| c.iter().map(|c| c.watts).sum::<f64>();
    let growing = [false, true].map(|lasting| nihilo_physics::growing(d, runs, lasting));
    let watts = nihilo_physics::watts(d, runs);
    let before = nihilo_physics::Heats { watts: &watts, growing: &growing[0], copper: &usual };
    let heat = |l, heats| nihilo_physics::heat_with(d, l, heats, d.limits.ambient_c.max);
    // Copper may be the only thing that a busy second warms more.
    let late_watts = nihilo_physics::lasting_watts(d, runs).or_else(|| (all(&late) > 1.02 * all(&usual)).then(|| watts.clone()));
    let then = late_watts.as_ref().map(|watts| nihilo_physics::Heats { watts, growing: &growing[1], copper: &late });
    let lasting = layout.and_then(|l| Some(heat(l, then.as_ref()?)));
    PhysicsReport {
        thermal: layout.map(|l| heat(l, &before)),
        endurance: layout.and_then(|l| Some(nihilo_physics::endurance(d, l, &before, then.as_ref()?, lasting.as_ref()?))),
        ten_minutes: layout
            .and_then(|l| Some(nihilo_physics::heat_after(d, l, &before, then.as_ref()?, d.limits.ambient_c.max, TEN_MINUTES))),
        lasting,
        rails: layout.map(|l| nihilo_physics::warmed(d, l, runs, nihilo_physics::rails(d, l, runs))).unwrap_or_default(),
        stated: nihilo_physics::stated(d, runs),
        from_nowhere: nihilo_physics::from_nowhere(d, runs),
        shunts: layout.map(|l| nihilo_physics::shunts(d, l, runs)).unwrap_or_default(),
        hot_loops: layout.map(|l| nihilo_physics::hot_loops(d, l, runs)).unwrap_or_default(),
        spacings: layout.map(|l| nihilo_physics::spacings(d, l, runs)).unwrap_or_default(),
        contacts: nihilo_physics::contacts(d, runs),
        edges: nihilo_physics::edges(d, runs),
        emissions: layout.map(|l| nihilo_physics::emissions(d, l, runs)).unwrap_or_default(),
    }
}

/// Currents that runs have shown, by the rules of the physics.
pub fn shown_by(d: &Design, runs: &[SimReport]) -> Shown {
    Shown::by(d, runs)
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
        format!("`net {}{volts} amps {}`", n.name, format_si(amps, Unit::Ampere))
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

/// What the source alone makes too large or too dear, wherever the parts come to stand.
pub fn beforehand(d: &Design, assemblies: &[AssemblySpec], all: &[solids::Made]) -> Diags {
    let mut found = Diags::default();
    let at = |(part, _)| Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    // No part stands over an edge, and the assembler has one side to fit.
    let least = Layout { placements: d.real_parts().map(at).collect(), ..Layout::default() };
    let bare = Layout::default();
    if d.limits.size_mm.is_some() && pieces::has_device(assemblies) {
        // How large a case gets the places of the parts decide: it is left out, and the board that it goes around is not.
        let there = Placed { design: d, layout: &bare, enclosure: None };
        // The solids are looked at again with the real board, and what is wrong with them is said then.
        let (together, _) = pieces::assembled(assemblies, all, Some(d), Some(there));
        let large = outside(&there, &together).and_then(|o| o.too_large(d));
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
