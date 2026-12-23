//! `nihilo fab`: everything a factory needs, or nothing.

use crate::package::{DIR, Package, Source, changed, source_state};
use crate::stages::{Sound, built, laid_out, sound};
use crate::{Context, Done, Outcome, board_picture, redteam, report, sim, view};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lab::{RedteamOptions, Watch, coverage, sheet, simulate, test_plan};
use nihilo_mech::{Enclosure, Solid, enclosure, jig};
use nihilo_native::Firmware;
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Millimetres of plastic to grams and prices go by volume.
pub const MM3_PER_CM3: f64 = 1000.0;
const PICTURE_PIXELS: f64 = 1200.0;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fab {
    /// Only lay out the board, check it and show it: quick, and nothing is written for the factory
    #[arg(long)]
    #[serde(default)]
    draft: bool,
    /// How many complete attempts at the layout to choose from
    #[arg(long, default_value_t = LayoutOptions::default().effort)]
    #[serde(default = "effort")]
    effort: u32,
    /// Where the layout begins; another number gives another board
    #[arg(long, default_value_t = LayoutOptions::default().seed)]
    #[serde(default = "seed")]
    seed: u64,
}

fn effort() -> u32 {
    LayoutOptions::default().effort
}
fn seed() -> u64 {
    LayoutOptions::default().seed
}

/// What the stages found out. The package is written from this.
pub struct Results {
    pub layout: Layout,
    pub enclosure: Option<Enclosure>,
    pub firmware: Option<Firmware>,
    pub runs: Vec<SimReport>,
    pub physics: PhysicsReport,
    pub cost: CostReport,
    pub attacks: RedteamReport,
    pub plan: TestPlan,
    pub coverage: Coverage,
    pub jig: Vec<Solid>,
}

impl Results {
    fn scene<'a>(&'a self, d: &'a Design, found: &'a Diags) -> view::Scene<'a> {
        view::Scene {
            design: d,
            layout: Some(&self.layout),
            enclosure: self.enclosure.as_ref(),
            runs: &self.runs,
            physics: Some(&self.physics),
            cost: Some(&self.cost),
            attacks: Some(&self.attacks),
            plan: Some(&self.plan),
            coverage: Some(&self.coverage),
            found,
            package: true,
        }
    }
}

impl Fab {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let options = LayoutOptions { seed: self.seed, effort: self.effort };
        if self.draft {
            return Ok(draft(s, &options, &mut ctx.watch()));
        }
        // What is manufactured is the state in which the command began.
        let source = source_state(&s.project)?;
        let mut found = Diags::default();
        let made = stages(&s, &options, &mut found, &mut ctx.watch());
        // The compiler read the source before its state was taken, and some stages read the
        // firmware anew. All of them must have seen what is packed.
        let now = source_state(&s.project)?;
        let touched: BTreeSet<&str> = changed(&source, &now).into_iter().chain(s.outdated(&source)).collect();
        if !touched.is_empty() {
            let text = format!("the source changed while the package was made: {}", Vec::from_iter(touched).join(", "));
            found.push(Diag::error("F040", text).help("run `nihilo fab` again, and leave the source alone until it is done"));
        }
        match made {
            Some(mut results) if !found.has_errors() => {
                let page = page(&s, &mut results, &found);
                let package = package(&s, &results, &source, page, &found)?;
                let written = package.write(&s.project)?;
                let images = pictures(&s.design, &results.layout, false);
                let text = format!(
                    "{}\nbuild/fab: {} files; order.md says how to order, `nihilo deploy` prepares it\n",
                    report::short(&s.design, &results),
                    written.len()
                );
                let result = json!({
                    "files": written, "board": board(&s.design, &results.layout),
                    "cost": results.cost, "coverage": results.coverage.share(),
                });
                Ok(Outcome { text, result, images, ..s.outcome(found) })
            }
            _ => {
                if s.project.build_dir().join(DIR).exists() {
                    let help = "do not order from it; `nihilo deploy` tells whether a package belongs to the source";
                    found.push(Diag::note("F040", "build/fab still holds an earlier package").help(help));
                }
                Ok(Outcome { text: "no package: a factory gets nothing that is known to fail\n".into(), ..s.outcome(found) })
            }
        }
    }
}

/// Every stage that can say something, cheap ones first. None when a stage could
/// not be reached.
fn stages(s: &Sound, o: &LayoutOptions, found: &mut Diags, w: &mut Watch) -> Option<Results> {
    let d = &s.design;
    if d.scenarios.iter().all(|s| s.expects.is_empty()) {
        let none = if d.scenarios.is_empty() { "the device has no scenario" } else { "no scenario expects anything" };
        let help = "write down what the device must do; `nihilo explain language` shows how";
        found.push(Diag::error("E040", format!("{none}, so nothing shows that the device works")).help(help));
        return None;
    }

    w.say("building firmware and simulator");
    let made = built(s, found);
    let (firmware, image) = take(made, found)?;
    let scenarios: Vec<&Scenario> = d.scenarios.iter().collect();
    let runs = take(simulate(&image, d, &scenarios, Fidelity::Exact, &view::recording(d), w), found)?;
    found.extend(nihilo_native::findings(d, &runs));

    let layout = take(laid_out(s, o, w), found)?;
    w.say("checking the board");
    found.extend(nihilo_fab::drc(d, &layout));
    let enclosure = take(enclosure(d, &layout), found)?;
    let physics = PhysicsReport {
        thermal: Some(nihilo_physics::heat(d, &layout, &nihilo_physics::watts(d, &runs), d.limits.ambient_c.max)),
        rails: nihilo_physics::rails(d, &layout, &runs),
        edges: nihilo_physics::edges(d, &runs),
        emissions: nihilo_physics::emissions(d, &layout, &runs),
    };
    found.extend(nihilo_physics::findings(d, &physics));
    let cost = cost(d, &layout, enclosure.as_ref());
    if let Some(x) = too_dear(d, &cost) {
        found.push(x);
    }
    if found.has_errors() {
        return None;
    }

    // The long ones, once everything else is fine.
    let attacks = take(nihilo_lab::redteam(&s.project, d, &RedteamOptions::default(), w), found)?;
    found.extend(redteam::findings(&attacks));
    // The test belongs to a circuit that is going to change now.
    if found.has_errors() {
        return None;
    }
    let mut plan = take(test_plan(&s.project, d, &layout, firmware.as_ref(), w), found)?;
    plan.notes.iter().for_each(|n| found.push(n.clone()));
    for step in &mut plan.steps {
        if let TestAction::Flash { image, .. } = &mut step.action {
            *image = image_path(d);
        }
    }
    let jig = take(jig(d, &layout, &plan), found)?;
    let coverage = take(coverage(&s.project, d, &layout, &plan, firmware.as_ref(), w), found)?;
    Some(Results { layout, enclosure, firmware, runs, physics, cost, attacks, plan, coverage, jig })
}

fn take<T>(r: Result<T, Diags>, found: &mut Diags) -> Option<T> {
    r.map_err(|diags| found.extend(diags)).ok()
}

pub fn printed(e: &Enclosure) -> impl Iterator<Item = &Solid> {
    [&e.base, &e.lid].into_iter().chain(&e.plungers)
}

/// What one of the quantity asked for costs, printed parts included.
pub fn cost(d: &Design, l: &Layout, e: Option<&Enclosure>) -> CostReport {
    let plastic = e.into_iter().flat_map(printed).map(Solid::volume).sum::<f64>() / MM3_PER_CM3;
    nihilo_fab::cost(d, l, plastic, d.limits.quantity)
}

pub fn too_dear(d: &Design, cost: &CostReport) -> Option<Diag> {
    let limit = d.limits.cost_usd.filter(|l| cost.total_usd > *l)?;
    let text = format!("one device costs {:.2} USD at {} pieces; `limits` allows {limit:.2}", cost.total_usd, cost.quantity);
    let mut items: Vec<(f64, String)> = cost.extras.iter().map(|x| (x.usd, x.what.clone())).collect();
    items.push((cost.parts_usd, "parts".into()));
    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    let largest: Vec<String> = items.iter().take(3).map(|(usd, what)| format!("{what} {usd:.2}")).collect();
    let help = format!("the largest items are {}; more pieces share the cost of setting up", largest.join(", "));
    Some(Diag::error("F030", text).help(help).data(json!({ "usd": cost.total_usd, "limit": limit })))
}

/// The board alone.
fn draft(s: Sound, o: &LayoutOptions, w: &mut Watch) -> Outcome {
    let mut found = Diags::default();
    let Some(l) = take(laid_out(&s, o, w), &mut found) else { return s.outcome(found) };
    found.extend(nihilo_fab::drc(&s.design, &l));
    let enclosure = take(enclosure(&s.design, &l), &mut found).flatten();
    let cost = cost(&s.design, &l, enclosure.as_ref());
    found.extend(too_dear(&s.design, &cost).map(Diags::from).unwrap_or_default());
    let mut b = board(&s.design, &l);
    b["cost"] = json!(cost);
    let mut text = String::new();
    let _ = writeln!(
        text,
        "{} x {} mm, {} parts, {} vias, {:.0} mm of tracks, {} connections missing",
        s.design.board.width_mm,
        s.design.board.height_mm,
        l.placements.len(),
        l.vias.len(),
        b["tracks_mm"].as_f64().unwrap_or(0.0),
        l.unrouted.len()
    );
    text.push_str(&report::size_and_cost(&s.design, &cost));
    let images = pictures(&s.design, &l, true);
    if let Some(paths) = take(crate::stages::write_all(&s.project, "draft", &images), &mut found) {
        let paths: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        let _ = writeln!(text, "{}", paths.join("  "));
    }
    Outcome { text, result: b, images, ..s.outcome(found) }
}

fn board(d: &Design, l: &Layout) -> serde_json::Value {
    let length: f64 = l.tracks.iter().map(|t| (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1)).sum();
    let place = |p: &Placement| json!({ "part": d.parts[p.part].path, "refdes": d.parts[p.part].refdes, "x_mm": p.x_mm, "y_mm": p.y_mm, "rot_deg": p.rot_deg, "layer": p.layer });
    json!({
        "width_mm": d.board.width_mm, "height_mm": d.board.height_mm, "outer_mm": d.outer_mm(), "vias": l.vias.len(),
        "tracks_mm": length, "unrouted": l.unrouted.len(), "placements": l.placements.iter().map(place).collect::<Vec<_>>(),
    })
}

/// Both sides as pictures: as they come from the factory, or with the outlines of the
/// parts that will stand there.
fn pictures(d: &Design, l: &Layout, parts: bool) -> Vec<(String, Vec<u8>)> {
    let scale = board_picture::scale_for(d, PICTURE_PIXELS);
    [("board-top.png", Layer::Top), ("board-bottom.png", Layer::Bottom)]
        .map(|(name, side)| (name.to_string(), board_picture::board(d, l, side, scale, parts)))
        .to_vec()
}

/// The page for those who decide. Waves and pictures were recorded for it alone and
/// leave the results: the other files keep the numbers.
fn page(s: &Sound, r: &mut Results, found: &Diags) -> String {
    let mut all = s.diags.clone();
    all.extend(found.clone());
    let page = view::page(&r.scene(&s.design, &all));
    for n in r.runs.iter_mut().flat_map(|r| &mut r.nodes) {
        n.waves.clear();
        n.frames.clear();
    }
    page
}

/// Where the package keeps the firmware.
fn image_path(d: &Design) -> String {
    format!("firmware/{}.bin", nihilo_fab::file_name(d))
}

fn package(s: &Sound, r: &Results, source: &Source, page: String, found: &Diags) -> Result<Package, Diags> {
    let (d, l) = (&s.design, &r.layout);
    let mut p = Package::new(d, source);
    for (name, bytes) in nihilo_fab::factory_files(d, l).into_iter().chain(nihilo_fab::kicad_project(d, l)) {
        p.add(&format!("electronics/{name}"), "", bytes);
    }
    for solid in r.enclosure.iter().flat_map(printed) {
        p.solid("mechanics", "printed part", solid);
    }
    let name = nihilo_fab::file_name(d);
    if let Some(f) = &r.firmware {
        let elf = std::fs::read(&f.elf).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", f.elf.display())))?;
        p.add(&image_path(d), "what is flashed, as it was simulated", f.image.clone());
        if d.firmware.image().is_none() {
            p.add(&format!("firmware/{name}.elf"), "the same with symbols, for a debugger", elf);
        }
    }
    p.add(view::IN_PACKAGE, "the device for those who decide: open it in a browser", page.into_bytes());
    for (name, what, value) in [
        ("sim", "all scenarios, fine tolerances", json!(sim::digest(d, &r.runs))),
        ("redteam", "all attacks", json!(r.attacks)),
        ("physics", "heat, copper, edges, emissions", json!(r.physics)),
        ("cost", "what one device costs", json!(r.cost)),
        ("coverage", "which assembly mistakes the test finds", json!(r.coverage)),
    ] {
        p.add(&format!("report/{name}.json"), what, serde_json::to_vec_pretty(&value).unwrap_or_default());
    }
    let mut remarks = s.diags.clone();
    remarks.extend(found.clone());
    p.add("report/report.md", "all results in words", report::full(d, r, &remarks).into_bytes());
    for (name, png) in pictures(d, l, false) {
        p.add(&format!("report/{name}"), "how the board will look", png);
    }
    let plan = serde_json::to_vec_pretty(&sheet(d, l, &r.plan, &r.coverage)).unwrap_or_default();
    p.add("test/plan.json", "what the jig does", plan);
    p.add("test/test.py", "leads the operator through the test", include_bytes!("../operator/test.py").to_vec());
    for solid in &r.jig {
        p.solid("test", "part of the jig, printed", solid);
    }
    let sheet = match &r.enclosure {
        Some(e) => nihilo_fab::order_sheet_with_screws(d, l, d.limits.quantity, e.screws.length_mm),
        None => nihilo_fab::order_sheet(d, l, d.limits.quantity),
    };
    p.add("order.md", "how to order", sheet.into_bytes());
    Ok(p)
}
