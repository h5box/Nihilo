//! `nihilo fab`: everything a factory needs, or nothing.

use crate::known::{Known, take, tell};
use crate::outside::Outside;
use crate::package::{DIR, Package, Source, changed, sha256, source_state};
use crate::stages::{Seen, Sound, attacked, broken, covered, keep_board, keep_report, left_behind, planned, sound};
use crate::steps::{self, Drawn};
use crate::weight::Weight;
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome, beds, board_picture, jig_sheet, prints, redteam, report, sim, solids, verdict, view, whole};
use nihilo_fab::LayoutOptions;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_lab::faults::FaultsReport;
use nihilo_lab::{FIRST, RedteamOptions, Watch, sheet};
use nihilo_lang::Found;
use nihilo_mech::{Enclosure, Solid, jig};
use nihilo_native::Firmware;
use nihilo_solid::Assembled;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const PICTURE_PIXELS: f64 = 1200.0;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fab {
    /// Only lay out the board, check it and show it; nothing is written for the factory. Pictures, size and price come first.
    /// How much a test of finished boards would find comes after them and can take minutes; where that is long work,
    /// it is left to `nihilo fab`
    #[arg(long)]
    #[serde(default)]
    pub draft: bool,
    /// Write the package as soon as the board can be ordered, and leave the test of finished boards, which can take longer
    /// than all the rest, to the next `nihilo fab`
    #[arg(long, conflicts_with = "draft")]
    #[serde(default)]
    pub test_later: bool,
    /// Of a machine: also write its labels, its wiring and the page of its steps in the language of this table, words.zh.csv
    #[arg(long, value_name = "CSV")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub words: Option<Table>,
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

/// What all stages found out. The package is written from this.
pub struct Results {
    /// The device with the currents that its board was laid out for.
    pub laid: Design,
    pub layout: Layout,
    pub enclosure: Option<Enclosure>,
    pub assembled: Vec<Assembled>,
    pub outside: Option<Outside>,
    pub weight: Option<Weight>,
    pub firmware: Vec<Firmware>,
    pub runs: Vec<SimReport>,
    pub physics: PhysicsReport,
    pub cost: CostReport,
    pub attacks: RedteamReport,
    pub faults: Option<FaultsReport>,
    /// None while it is still worked out: the board does not depend on it.
    pub test: Option<Tested>,
}

/// The test of finished boards, and what it is worth.
pub struct Tested {
    pub plan: TestPlan,
    pub coverage: Coverage,
    pub jig: Vec<Solid>,
    /// Why there is none, although the test needs one.
    pub no_jig: Vec<Diag>,
}

impl Results {
    /// None when a stage has not spoken. Waves and pictures were recorded for the page
    /// alone; all other files keep the numbers.
    fn of(d: &Design, k: &Known) -> Option<Results> {
        let quiet = |n: &NodeReport| NodeReport { waves: Vec::new(), frames: Vec::new(), ..n.clone() };
        let quiet = |r: &SimReport| SimReport { nodes: r.nodes.iter().map(quiet).collect(), ..r.clone() };
        let test = k.plan.clone().zip(k.coverage.clone());
        Some(Results {
            laid: k.shown.stated(d),
            layout: k.layout.clone()?,
            enclosure: k.enclosure.clone(),
            assembled: k.assembled.clone(),
            outside: k.outside.clone(),
            weight: k.weight.clone(),
            firmware: k.firmware.clone(),
            runs: k.runs.iter().map(quiet).collect(),
            physics: k.physics.clone()?,
            cost: k.cost.clone()?,
            attacks: k.attacks.clone()?,
            faults: k.faults.clone(),
            test: test.map(|(plan, coverage)| Tested { plan, coverage, jig: k.jig.clone(), no_jig: k.no_jig.clone() }),
        })
    }
}

impl Fab {
    /// Whether nobody asked for another layout than the usual one.
    pub fn usual(&self) -> bool {
        (self.effort, self.seed) == (effort(), seed())
    }

    pub fn layout(&self) -> LayoutOptions {
        LayoutOptions { seed: self.seed, effort: self.effort }
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return whole::fab(self, &m, ctx);
        }
        if self.words.is_some() {
            let e = Diag::error("M020", "`--words` is for the package of a machine, and this is a device");
            return Err(e.help("`nihilo solids --words` writes the page of its steps in another language").into());
        }
        let mut s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let options = self.layout();
        if self.draft {
            return Ok(draft(s, &options, &mut ctx.watch()));
        }
        // What is manufactured is the state in which the command began.
        let mut source = source_state(&s.project)?;
        let mut k = Known::new(&s.design);
        // It would hold its promises as well as one whose firmware stands still.
        for chip in s.design.mcus().filter(|chip| s.design.firmware_of(*chip).is_none()) {
            let path = &s.design.parts[chip].path;
            let text = format!("{path} has no firmware: the factory would get a device with an empty chip");
            k.found.push(Diag::error("C050", text).about(path).help("list its C files in nihilo.toml: `nihilo explain C050` shows how"));
        }
        // Minutes before the runs and the layout come to the same end.
        k.found.extend(crate::known::beforehand(&s.design, &s.assemblies, &s.solids, &s.diags));
        let done = stages(&s, &options, &mut k, &mut ctx.watch()).is_some();
        s.answered(&k.runs, k.physics.is_some());
        let mut touched = touched(&s, &source, &mut k.found)?;
        if done && !k.found.has_errors() {
            // Nobody who only wants the boards has to wait for the longest stage.
            let early = !tested_before(&s, &k);
            if early {
                write(&s, &k, &mut source)?;
                let then = if self.test_later { "was put off" } else { "is worked out now and added then" };
                (ctx.progress)(&format!("build/fab: the board is written and can be ordered; its test {then}"));
            }
            let done = !(early && self.test_later) && tested(&s, &mut k, &mut ctx.watch()).is_some();
            touched = self::touched(&s, &source, &mut k.found)?;
            if done && !k.found.has_errors() {
                let taken = s.taken.told() + &left_behind(&s.project);
                let mut out = packed(s, k, &mut source)?;
                out.text += &taken;
                return Ok(out);
            }
            if early {
                let help = "`nihilo fab` goes on where it was: all but the test is known";
                k.found.push(Diag::note("F040", format!("build/fab holds the board, {NO_TEST}")).help(help));
                let text = format!("build/fab: the board can be ordered, {NO_TEST}\n{}{}", s.taken.told(), left_behind(&s.project));
                return Ok(Outcome { text, ..s.outcome(k.found) });
            }
        }
        if s.project.build_dir().join(DIR).exists() {
            let help = "do not order from it; `nihilo deploy` tells whether a package belongs to the source";
            k.found.push(Diag::note("F040", "build/fab still holds an earlier package").help(help));
        }
        let mut text = "no package: a factory gets nothing that is known to fail\n".to_string();
        text += &k.attacks.as_ref().map(redteam::judged).unwrap_or_default();
        if let Some(r) = &k.first {
            let bad = r.attacks.iter().filter(|a| a.verdict > a.tolerated).count();
            let _ = writeln!(
                text,
                "attacked so far only with the {} that are cheapest, {bad} of them do harm: all others wait for a board without errors",
                r.attacks.len()
            );
        }
        let mut result = Value::Null;
        // What ran is worth a look, unless the source is another one by now.
        if touched.is_empty() && !k.runs.is_empty() && !ctx.cancelled() {
            let (words, page, wrong) = view::drawn(&s.project, &k.scene(&s.design, &s.remarks(&k.found), false), &Words::english(), None)?;
            text.push_str(&words);
            k.found.extend(wrong);
            result = page;
            if let Some(r) = &k.first {
                let bad = r.attacks.iter().filter(|a| a.verdict > a.tolerated).count();
                result["attacked_first"] = json!({ "attacks": r.attacks.len(), "harmful": bad });
            }
        }
        text += &(s.taken.told() + &left_behind(&s.project));
        Ok(Outcome { text, result, ..s.outcome(k.found) })
    }
}

/// What is said wherever the package has no test.
pub const NO_TEST: &str = "but no test of finished boards yet";

/// Files that are not what they were when the command began. The compiler read the source before
/// its state was taken, and some stages read the firmware anew: all of them must have seen what is packed.
fn touched(s: &Sound, source: &Source, found: &mut Diags) -> Result<BTreeSet<String>, Diags> {
    let now = source_state(&s.project)?;
    let touched: BTreeSet<String> = changed(source, &now).into_iter().chain(s.outdated(source)).map(String::from).collect();
    if !touched.is_empty() {
        let text = format!("the source changed while the package was made: {}", Vec::from_iter(touched.iter().cloned()).join(", "));
        found.push(Diag::error("F040", text).help("run `nihilo fab` again, and leave the source alone until it is done"));
    }
    Ok(touched)
}

/// Every stage that can say something about the board, cheap ones first. None when a stage could
/// not be reached.
fn stages(s: &Sound, o: &LayoutOptions, k: &mut Known, w: &mut Watch) -> Option<()> {
    // Without a promise there is nothing to keep, and without firmware nothing that runs.
    if !k.found.has_errors() {
        k.simulate(s, nihilo_native::final_word(&s.design), w);
        k.found.extend(verdict::by_mean(&s.design, &k.runs));
    }
    if k.runs.is_empty() {
        return None;
    }
    let works = !k.found.has_errors();
    k.lay_out(s, o, w);
    if k.found.has_errors() {
        // Whoever has to change the board hears at once what destroys the circuit on it.
        tell(&k.found, &mut k.told, w);
        if works && k.layout.is_some() {
            w.say("with these errors there will be no package; only the cheapest attacks are tried, for whoever changes the board now. Who knows enough may stop here: the board and the scenarios are kept");
            let only = vec![FIRST.to_string()];
            let attacks = take(attacked(s, k.image.as_ref()?, &RedteamOptions { only, ..RedteamOptions::default() }, w), &mut k.found)?;
            k.found.extend(redteam::findings(&attacks));
            k.first = Some(attacks);
        }
        return None;
    }

    // The long ones, once everything else is fine.
    let d = &s.design;
    let layout = k.layout.as_ref()?;
    out_of_reach(d, layout, &k.firmware, &mut k.found, w);
    // Whoever hears of the heat now need not wait for the end to change the board.
    tell(&k.found, &mut k.told, w);
    // Seconds, and without it all the minutes of the attacks would lead to no package.
    let work = take(nihilo_lab::starts(&s.project, d, layout, &k.firmware, w), &mut k.found)?;
    w.say(format!("to come: the attacks, then build/fab is written; then its test, {work}"));
    let attacks = take(attacked(s, k.image.as_ref()?, &RedteamOptions::default(), w), &mut k.found)?;
    k.found.extend(redteam::findings(&attacks));
    k.attacks = Some(attacks);
    k.faults = take(broken(s, w), &mut k.found)?;
    k.found.extend(k.faults.as_ref().map_or_else(Diags::default, |r| r.diags.clone()));
    // The test belongs to a circuit that is going to change now.
    (!k.found.has_errors()).then_some(())
}

/// Whoever can still move a contact hears at once which one the jig does not get to.
fn out_of_reach(d: &Design, l: &Layout, f: &[Firmware], found: &mut Diags, w: &mut Watch) {
    for note in nihilo_lab::contacts(d, l, f) {
        w.say(note.headline());
        found.push(note);
    }
}

/// What the plan has to say, unless it was said before there was one.
fn noted(notes: &[Diag], found: &mut Diags) {
    for n in notes {
        if !found.0.contains(n) {
            found.push(n.clone());
        }
    }
}

/// Whether the test of this board is known from an earlier run.
fn tested_before(s: &Sound, k: &Known) -> bool {
    let (Some(image), Some(l)) = (&k.image, &k.layout) else { return false };
    crate::stages::tested_before(s, image, l, &k.firmware)
}

/// The test of finished boards. None when it could not be worked out.
fn tested(s: &Sound, k: &mut Known, w: &mut Watch) -> Option<()> {
    let d = &s.design;
    let layout = k.layout.as_ref()?;
    let firmware = &k.firmware[..];
    let image = k.image.as_ref()?;
    let mut plan = take(planned(s, image, layout, firmware, w), &mut k.found)?;
    noted(&plan.notes, &mut k.found);
    for step in &mut plan.steps {
        if let TestAction::Flash { image, sha256, .. } = &mut step.action
            && let Some(f) = firmware.iter().find(|f| f.sha256 == *sha256)
        {
            *image = format!("firmware/{}.bin", firmware_name(d, f.chip));
        }
    }
    let plan = &*k.plan.insert(plan);
    // The device can be made without a jig.
    match jig(d, layout, plan) {
        Ok(solids) => k.jig = solids,
        Err(why) => {
            k.no_jig = why.0.into_iter().map(|x| Diag { severity: Severity::Warning, ..x }).collect();
            k.no_jig.iter().for_each(|x| k.found.push(x.clone()));
        }
    }
    k.coverage = Some(take(covered(s, image, layout, plan, firmware, w), &mut k.found)?);
    Some(())
}

/// Writes the package with all that is known, and the board beside the source: it was judged, and stays from now on.
/// Returns also what is wrong with how the page is to be arranged.
fn write(s: &Sound, k: &Known, source: &mut Source) -> Result<(Results, Vec<Artifact>, Diags), Diags> {
    let d = &s.design;
    if let Some(l) = &k.layout {
        let files = keep_board(&s.project, d, &k.shown, l)?;
        source.extend(files.iter().map(|(file, text)| (file.to_string(), sha256(text.as_bytes()))));
    }
    let remarks = s.remarks(&k.found);
    let scene = k.scene(d, &remarks, true);
    keep_report(&s.project, Seen::Whole, &view::told(&scene));
    let r = Results::of(d, k).expect("every stage of the board has spoken");
    let judged = verdict::own(&verdict::BoardVerdict::of(d, &r, &k.found));
    let (page, wrong) = view::page(Some(&s.project), &scene, judged, &Words::english(), None)?;
    let mut package = package(s, &r, source, &page, &k.found)?;
    if r.test.is_none() {
        package.lacks(NO_TEST);
    }
    let written = package.write(&s.project)?;
    view::write(&s.project, page.as_bytes())?;
    Ok((r, written, wrong))
}

/// Writes the package and tells about it.
fn packed(s: Sound, k: Known, source: &mut Source) -> Done {
    let (r, written, wrong) = write(&s, &k, source)?;
    let (d, mut found) = (&s.design, k.found);
    found.extend(wrong);
    let text = format!(
        "{}\n{}build/fab: {} files; order.md says how to order, `nihilo deploy` prepares it\n\
         build/view.html: the page for whoever decides\n",
        report::short(d, &r),
        unnamed_text(d, &r.layout),
        written.len()
    );
    let result = json!({ "files": written, "board": board(d, &r.layout, r.outside.as_ref(), r.weight.as_ref()), "cost": r.cost, "coverage": r.test.as_ref().map(|t| t.coverage.share()) });
    let images = pictures(d, &r.layout, false);
    Ok(Outcome { text, result, images, ..s.outcome(found) })
}

/// The board alone.
fn draft(s: Sound, o: &LayoutOptions, w: &mut Watch) -> Outcome {
    let mut k = Known::default();
    let unplayed = crate::stages::unplayed(&s.project, &s.design)
        .map(|why| format!("{why}: large currents have room only where `amps` states them, and `nihilo fab` may place parts otherwise"));
    // Before the minutes that it takes, not after them.
    if let Some(why) = &unplayed {
        w.say(format!("a draft: {why}"));
    }
    k.lay_out(&s, o, w);
    let (Some(l), Some(cost)) = (&k.layout, &k.cost) else { return refused(s, k.found) };
    let mut b = board(&s.design, l, k.outside.as_ref(), k.weight.as_ref());
    b["cost"] = json!(cost);
    b["currents_known"] = json!(unplayed.is_none());
    let mut text = unplayed.map_or_else(String::new, |why| format!("a draft: {why}\n"));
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
    text.push_str(&unnamed_text(&s.design, l));
    text.push_str(&report::size_and_cost(&s.design, cost, k.outside.as_ref(), k.weight.as_ref(), k.enclosure.is_some()));
    // The board is what was asked for: it is there and can be looked at before the test is.
    let images = pictures(&s.design, l, true);
    let drawn = take(crate::stages::write_all(&s.project.build_dir(), "draft", &images), &mut k.found);
    let drawn = drawn.map(|paths| paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("  "));
    w.say(format!("{text}{}", drawn.as_deref().unwrap_or_default()));
    tell(&k.found, &mut k.told, w);
    if own_warmth(&s, l, &mut k.found, &mut b, &mut text, w) {
        tell(&k.found, &mut k.told, w);
    }
    match worth(&s, l, &mut k.found, w) {
        Ok(c) => {
            text.push_str(&report::found_by_test(&s.design, &c, None));
            b["coverage"] = json!(c.share());
        }
        Err(Unknown { why, work }) => {
            let roughly = work.map_or(String::new(), |work| format!(", {work}"));
            let _ = writeln!(text, "test      not looked at: {why}{roughly}");
            b["no_coverage"] = json!(why);
            // How quick this computer is says nothing about the board.
            if let Some(work) = work {
                b["host_seconds"] = json!(work.seconds);
            }
        }
    }
    text.push_str(
        "nothing but a draft: no promise was held against the device, nothing was attacked or packed, and how hot parts get, voltage drop and radiation of the copper are not judged\n",
    );
    if let Some(paths) = drawn {
        let _ = writeln!(text, "{paths}");
    }
    text += &(s.taken.told() + &left_behind(&s.project));
    Outcome { text, result: b, images, ..s.outcome(k.found) }
}

/// No layout: the arrangement that comes closest is drawn, if there is one.
fn refused(s: Sound, mut found: Diags) -> Outcome {
    let d = &s.design;
    let stands = |p: &Value| {
        let mm = |what: &str| p[what].as_f64();
        let face = serde_json::from_value(p["face"].clone()).ok()?;
        Some(Placement { part: d.part_by_path(p["part"].as_str()?)?, x_mm: mm("x_mm")?, y_mm: mm("y_mm")?, rot_deg: mm("rot_deg")?, face })
    };
    let nearest = found.0.iter().find_map(|x| x.data["arrangement"].as_array()?.iter().map(stands).collect::<Option<Vec<_>>>());
    let Some(placements) = nearest else { return s.outcome(found) };
    let mut images = pictures(d, &Layout { placements, ..Layout::default() }, true);
    // There is no copper yet.
    images.retain(|(name, _)| ["board-top.png", "board-bottom.png"].contains(&&name[..]));
    let drawn = take(crate::stages::write_all(&s.project.build_dir(), "draft", &images), &mut found).unwrap_or_default();
    let drawn: Vec<String> = drawn.iter().map(|p| p.display().to_string()).collect();
    let text = format!("no layout; the arrangement that comes closest, without tracks: {}\n", drawn.join("  "));
    Outcome { text, images, ..s.outcome(found) }
}

/// Parts whose name found no room on the board, by name.
fn unnamed<'d>(d: &'d Design, l: &Layout) -> Vec<&'d str> {
    nihilo_fab::unnamed(d, l).into_iter().map(|p| &d.parts[p.part].refdes[..]).collect()
}

fn unnamed_text(d: &Design, l: &Layout) -> String {
    /// A line is enough: all of them are in what `--json` prints.
    const SHOWN: usize = 12;
    let all = unnamed(d, l);
    let more = if all.len() > SHOWN { format!(" and {} more", all.len() - SHOWN) } else { String::new() };
    if all.is_empty() { String::new() } else { format!("no room for the names of {}{more}\n", all[..all.len().min(SHOWN)].join(", ")) }
}
/// What a thermometer feels of its own device is asked before the last track is laid. The scenarios are played as for a page, which takes
/// seconds and is kept. False if there is no thermometer for the air.
fn own_warmth(s: &Sound, l: &Layout, found: &mut Diags, b: &mut Value, text: &mut String, w: &mut Watch) -> bool {
    let d = &s.design;
    if !nihilo_physics::has_thermometer(d) || d.stories().next().is_none() {
        return false;
    }
    let mut played = Known::default();
    played.simulate_draft(s, w);
    if played.runs.is_empty() {
        let why = played.found.0.iter().find(|x| x.is_error()).map_or("no scenario is short enough", |x| &x.message);
        let _ = writeln!(text, "warmth    not looked at: {why}");
        return false;
    }
    found.0.extend(played.found.0.into_iter().filter(|x| x.code == "S050"));
    let all = nihilo_physics::own_warmth(d, l, &played.runs);
    let told = report::own_warmth(d, &all);
    w.say(told.trim_end());
    text.push_str(&told);
    let of = |x: &nihilo_physics::OwnWarmth| {
        let rises: Vec<_> = x.rises.iter().map(|(name, k)| json!({ "scenario": name, "kelvin": k })).collect();
        json!({ "part": d.parts[x.part].path, "rises": rises })
    };
    b["own_warmth"] = json!(all.iter().map(of).collect::<Vec<_>>());
    true
}

/// Why nobody can say what a test would find, and how much work it is where that is the reason.
struct Unknown {
    why: String,
    work: Option<nihilo_lab::Work>,
}

/// What the test of finished boards would find on this one, or why nobody can say. Who hears
/// it here can still give the test more to go by.
fn worth(s: &Sound, l: &Layout, found: &mut Diags, w: &mut Watch) -> Result<Coverage, Unknown> {
    let d = &s.design;
    if let Some(chip) = d.mcus().find(|chip| d.firmware_of(*chip).is_none()) {
        return Err(Unknown { why: format!("{} has no firmware yet", d.parts[chip].path), work: None });
    }
    // The board is no worse for it, and `nihilo fab` says it as an error.
    let first = |why: Diags| Unknown { why: why.0.first().map_or(String::new(), |x| x.message.clone()), work: None };
    let (firmware, image) = crate::stages::built(s, found, w).map_err(first)?;
    out_of_reach(d, l, &firmware, found, w);
    if !crate::stages::tested_before(s, &image, l, &firmware) {
        let work = nihilo_lab::starts(&s.project, d, l, &firmware, w).map_err(first)?;
        // Whoever asks for a draft wants to see the board, not to wait for its test.
        if work.is_long() {
            return Err(Unknown { why: "it takes long, and `nihilo fab` does it".into(), work: Some(work) });
        }
    }
    let plan = planned(s, &image, l, &firmware, w).map_err(first)?;
    let c = covered(s, &image, l, &plan, &firmware, w).map_err(first)?;
    noted(&plan.notes, found);
    Ok(c)
}

fn board(d: &Design, l: &Layout, outside: Option<&Outside>, weight: Option<&Weight>) -> Value {
    let um = |mm: f64| (mm * 1000.0).round() / 1000.0;
    let length: f64 = l.tracks.iter().map(|t| (t.to.0 - t.from.0).hypot_(t.to.1 - t.from.1)).sum();
    let place = |p: &Placement| json!({ "part": d.parts[p.part].path, "refdes": d.parts[p.part].refdes, "x_mm": um(p.x_mm), "y_mm": um(p.y_mm), "rot_deg": p.rot_deg, "layer": p.face });
    let outer = d.outer_mm().map(|(x, y, z)| [x, y, z].map(um));
    let window = |(p, deep): (PartId, f64)| (d.parts[p].path.clone(), json!(um(deep)));
    let light = |(p, deep, hole): (PartId, f64, f64)| (d.parts[p].path.clone(), json!({ "deep": um(deep), "hole": hole }));
    let size: [f64; 3] = outside.map_or_else(|| d.size_mm().into(), |o| o.mm);
    let size = size.map(um);
    json!({
        "width_mm": d.board.width_mm, "height_mm": d.board.height_mm, "outer_mm": outer, "size_mm": size, "plugged_mm": outside.and_then(|o| o.plugged.as_ref()).map(|p| p.0.map(um)), "mass_g": weight.map(|w| w.grams.map(um)), "vias": l.vias.len(),
        "tallest": d.highest(),
        "windows_mm": d.windows_mm().into_iter().map(window).collect::<serde_json::Map<_, _>>(),
        "lights_mm": d.lights_mm().into_iter().map(light).collect::<serde_json::Map<_, _>>(),
        "tracks_mm": um(length), "unrouted": l.unrouted.len(), "unnamed": unnamed(d, l), "placements": l.placements.iter().map(place).collect::<Vec<_>>(),
    })
}

/// Both sides as pictures: as they come from the factory, or with the outlines of the
/// parts that will stand there. Between them the copper inside, seen from the top.
fn pictures(d: &Design, l: &Layout, parts: bool) -> Vec<(String, Vec<u8>)> {
    let scale = board_picture::scale_for(d, PICTURE_PIXELS);
    let one = |layer| match d.board.face(layer) {
        Some(side) => board_picture::board(d, l, side, scale, parts),
        None => board_picture::inside(d, l, layer, scale),
    };
    d.board.coppers().map(|layer| (format!("board-{}.png", String::from(d.board.copper_name(layer))), one(layer))).collect()
}

/// What the files of a firmware are called: like the device, and with several like the chip too.
pub fn firmware_name(d: &Design, chip: PartId) -> String {
    let device = nihilo_fab::file_name(d);
    if d.firmware.len() > 1 { format!("{device}-{}", d.parts[chip].path) } else { device }
}

/// Without the time that the computer took: the same source makes the same package.
fn timeless(mut report: Value) -> Value {
    let reports = match &mut report {
        Value::Array(all) => all.as_mut_slice(),
        one => std::slice::from_mut(one),
    };
    for object in reports.iter_mut().filter_map(Value::as_object_mut) {
        object.remove("host_seconds");
    }
    report
}

fn package(s: &Sound, r: &Results, source: &Source, page: &str, found: &Diags) -> Result<Package, Diags> {
    let (d, l) = (&s.design, &r.layout);
    let mut p = Package::new(d, source);
    let beside = nihilo_fab::Beside {
        door_mm: r.enclosure.as_ref().and_then(|e| e.door_screws).map(|s| s.length_mm),
        screw_mm: r.enclosure.as_ref().map(|e| e.screws.length_mm),
        jig: r.test.as_ref().is_some_and(|t| !t.jig.is_empty()),
        no_jig: r.test.iter().flat_map(|t| &t.no_jig).map(report::with_help).collect(),
        case: r.enclosure.iter().flat_map(Enclosure::printed).map(|s| s.name.clone()).collect(),
        solids: solids::bodies(&s.solids, &r.assembled),
        untested: r.test.is_none(),
        unfound: r.test.iter().flat_map(|t| report::unfound(d, &t.coverage).into_iter().take(3)).collect(),
        air: report::by_air(d, &r.physics).into_iter().map(|line| format!("The heat was {line}.")).collect(),
        untried: r.faults.as_ref().map(|f| f.open()).unwrap_or_default(),
    };
    for (name, bytes) in nihilo_fab::factory_files_with(d, l, &beside).into_iter().chain(nihilo_fab::kicad_project(&r.laid, l)) {
        p.add(&format!("electronics/{name}"), "", bytes);
    }
    for solid in r.enclosure.iter().flat_map(Enclosure::printed) {
        p.solid("mechanics", "printed part", solid);
    }
    for solid in &s.solids {
        let what = solids::how(solid);
        for (name, bytes) in solids::files(solid)? {
            p.add(&format!("mechanics/solids/{name}"), &what, bytes);
        }
    }
    for (name, bytes) in prints::files(&prints::all(&s.solids, &solids::counts(&s.solids, &r.assembled))?, beds::USUAL)? {
        p.add(&format!("mechanics/solids/{name}"), "how the solids lie in the printer", bytes);
    }
    let order: Vec<&nihilo_solid::Assembled> = r.assembled.iter().collect();
    let drawn = Drawn::new(&order);
    for a in &r.assembled {
        p.add(&format!("mechanics/solids/{}.md", a.name), "how it is put together, and of what", solids::sheet(a, &drawn).into_bytes());
    }
    for (name, bytes) in steps::files(&drawn, &d.name, &order, None) {
        p.add(&format!("mechanics/solids/{name}"), "the steps with pictures, steps.html all in one", bytes);
    }
    for f in &r.firmware {
        let name = firmware_name(d, f.chip);
        let elf = std::fs::read(&f.elf).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", f.elf.display())))?;
        for (end, bytes) in f.files() {
            let what = if f.loaded.is_some() { "what is loaded, as it was simulated" } else { "what is flashed, as it was simulated" };
            p.add(&format!("firmware/{name}.{end}"), what, bytes);
        }
        if d.firmware_of(f.chip).is_some_and(|spec| spec.image().is_none()) {
            p.add(&format!("firmware/{name}.elf"), "the same with symbols, for a debugger", elf);
        }
    }
    p.add(view::IN_PACKAGE, "the device for those who decide: open it in a browser", page.as_bytes().to_vec());
    for (name, what, value) in [
        ("sim", "all scenarios, fine tolerances", timeless(json!(sim::digest(d, &r.runs)))),
        ("redteam", "all attacks", timeless(json!(r.attacks))),
        ("physics", "heat, copper, edges, emissions", json!(r.physics)),
        ("cost", "what one device costs", json!(r.cost)),
    ] {
        p.add(&format!("report/{name}.json"), what, serde_json::to_vec_pretty(&value).unwrap_or_default());
    }
    if let Some(f) = &r.faults {
        p.add("report/faults.md", "what every single broken part does", f.page().into_bytes());
    }
    let verdict = verdict::BoardVerdict::of(d, r, found);
    p.add(
        verdict::FILE,
        "what the board was asked and what nobody has judged, for the machines with it",
        serde_json::to_vec_pretty(&verdict).unwrap_or_default(),
    );
    let words = report::full(&r.laid, r, &s.remarks(found)) + &verdict::section(&verdict);
    p.add("report/report.md", "all results in words", words.into_bytes());
    for (name, png) in pictures(d, l, false) {
        p.add(&format!("report/{name}"), "how the board will look", png);
    }
    if let Some(t) = &r.test {
        let found = serde_json::to_vec_pretty(&json!(t.coverage)).unwrap_or_default();
        p.add("report/coverage.json", "which assembly mistakes the test finds", found);
        let mut plan = sheet(d, l, &t.plan, &t.coverage);
        if !t.no_jig.is_empty() {
            plan["no_jig"] = json!(t.no_jig.iter().map(|x| &x.message).collect::<Vec<_>>());
        }
        p.add("test/plan.json", "what the test does", serde_json::to_vec_pretty(&plan).unwrap_or_default());
        p.add("test/test.py", "leads the operator through the test", include_bytes!("../operator/test.py").to_vec());
        for solid in &t.jig {
            p.solid("test", "part of the jig, printed", solid);
        }
        if !t.jig.is_empty() {
            let text = jig_sheet::sheet(d, l, &t.plan, &t.coverage, &t.jig);
            p.add("test/jig.md", "how the jig is printed, put together and wired", text.into_bytes());
        } else if !t.no_jig.is_empty() {
            let text = jig_sheet::without(d, l, &t.plan, &t.coverage, &t.no_jig);
            p.add("test/jig.md", "why there is no jig, and how to test without one", text.into_bytes());
        }
    }
    p.add("order.md", "how to order", nihilo_fab::order_sheet_with(d, l, d.limits.quantity, &beside).into_bytes());
    Ok(p)
}
