//! A large machine with all boards in their small form, see `nihilo small`: what a board does alone was judged with the board alone, and here is only
//! asked what they do to each other.

use crate::stages::{Sound, building, running};
use crate::{Context, small};
use nihilo_ir::machine::{JointKind, Machine, MachineExpectation, MachineScenario, UnitId};
use nihilo_ir::{Design, Diag, Diags, ElementKind, Expectation, Fidelity, NetId, PartId, Scenario, SimReport};
use nihilo_lab::plan::faults::{hold, load};
use nihilo_lab::{News, side_by_side};
use nihilo_lang::{CompiledMachine, Project};
use nihilo_native::small::{LOOK, Range, Runs, Span, build, judged};
use nihilo_native::{At, Image, Moves, RunOptions, Session, SessionOptions, Stand, build_firmware, build_with, final_word, run_while};
use std::path::Path;

/// Seconds of all boards with a program together that are played in full without being asked for: some ten minutes on four cores.
const MANY: f64 = 100.0;

/// Whether the scenario takes too long with every board in full. Joints are made of few numbers by other means, see [`crate::quick`].
pub fn large(m: &Machine, sc: &MachineScenario) -> bool {
    let programs = m.units.iter().map(|u| m.designs[u.design].firmware.len()).sum::<usize>() as f64;
    let stands = m.loose.is_none() && m.joints.iter().all(|j| j.kind == JointKind::Fixed);
    stands && programs * sc.duration > MANY
}

/// What the scenario asks that a small form does not know. It was compared by what is seen, heard and said, and by the current of the supply.
fn beyond(m: &Machine, sc: &MachineScenario) -> Option<String> {
    use Expectation::{
        Blinks, Color, ColorThroughout, Frequency, Lit, LitThroughout, NotReceived, Pulses, Received, Shows, ShowsThroughout, Stays,
    };
    if !m.presses(sc).is_empty() {
        return Some("it presses a stop, and what that cuts is measured in full".into());
    }
    let open = sc.expects.iter().find(|e| match &e.check {
        MachineExpectation::Unit { check, .. } => !matches!(
            check,
            Received { .. }
                | NotReceived { .. }
                | Stays { .. }
                | Blinks { .. }
                | Lit { .. }
                | LitThroughout { .. }
                | Color { .. }
                | ColorThroughout { .. }
                | Shows { .. }
                | ShowsThroughout { .. }
                | Frequency { .. }
                | Pulses { .. }
        ),
        MachineExpectation::Temperature { .. } => true,
        _ => false,
    })?;
    Some(format!("`{}` asks for a number that only the full circuit has", open.text))
}

/// Nothing but resistors: there is no smaller form, and nothing that could leave a range.
fn bare(d: &Design) -> bool {
    let plain = |p: usize| d.def(p).behavior.is_none() && d.parts[p].elements.iter().all(|e| e.kind == ElementKind::Resistor);
    d.firmware.is_empty() && d.scenarios.is_empty() && (0..d.parts.len()).filter(|p| d.def(*p).on_board()).all(plain)
}

/// The small form of a device, and with what it was tried.
struct Form {
    place: String,
    sound: Sound,
    range: Range,
    /// How many scenarios of its own it was compared in, and how many trials with what a machine asks of it.
    scenarios: usize,
    trials: usize,
}

/// All boards of a machine in their small form.
pub struct Between {
    pub stand: Stand,
    /// By design; `None` for what is [`bare`].
    forms: Vec<Option<Form>>,
}

/// Ohms between a net and what holds it at a voltage in a trial: of a plug, and of a supply, against which another source may work.
const HOLDS: [f64; 2] = [1.0, 10e-3];
/// So many times what flows in the machine is taken in a trial.
const TAKES_MORE: f64 = 1.1;
/// Of the voltage of a supply: below it a chip that hangs there does not work yet, and takes less the less it has.
const WORKS_FROM: f64 = 0.9;

/// One more comparison: what touches the nets of a board, and how warm it is.
struct Trial {
    what: String,
    touch: Vec<(NetId, Touch)>,
    ambient_c: f64,
}

/// What stands beside the board and touches one of its nets.
enum Touch {
    /// So many amperes to ground, on top of what the board takes itself, from so many volts on.
    Load(f64, f64),
    /// So many volts from behind so many ohms.
    Hold(f64, f64),
}

impl Form {
    /// The inner `Err` is why the device has none that may be used.
    fn new(project: &Project, place: &str, ctx: &mut Context) -> Result<Result<Form, String>, Diags> {
        let mut progress = |line: &str| (ctx.progress)(&format!("{place}: {line}"));
        let mut inner = Context { dir: project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
        let Ok(s) = running(&inner)? else { return Ok(Err(format!("`{place}` has errors when it is alone"))) };
        let make = || build(&s.project, &s.design, &build_firmware(&s.project, &s.design)?);
        let image = match building("making the small form", &mut inner.watch(), make) {
            Ok(image) => image,
            Err(e) if e.0.iter().any(|x| x.code == "S042") => {
                return Ok(Err(format!("`{place}` has no small form: {}", e.0.first().map_or("", |x| &x.message))));
            }
            Err(e) => return Err(e),
        };
        let tried = small::tried(&s, &image, &mut inner)?;
        if !tried.differs.is_empty() {
            return Ok(Err(format!("the small form of `{place}` is not the same as the board in {}", tried.differs.join(", "))));
        }
        let Some(range) = tried.range else {
            return Ok(Err(format!("`{place}` has no scenario in which its small form was compared with the board")));
        };
        let scenarios = s.design.scenarios.len() - tried.open.len();
        Ok(Ok(Form { place: place.into(), sound: s, range, scenarios, trials: 0 }))
    }

    /// What has to be tried before the form holds for `need` as well.
    fn trials(&self, need: &Range, usual_c: f64) -> Vec<Trial> {
        let d = &self.sound.design;
        let nets: Vec<(NetId, &String, &Span, &Span)> = (need.nets.iter())
            .filter_map(|(name, n)| Some((d.nets.iter().position(|x| x.name == *name)?, name, n, self.range.nets.get(name)?)))
            .collect();
        let ohms = |was: &Span| HOLDS[usize::from(was.amps.is_some())];
        let mut all = Vec::new();
        let mut add = |what: &str, touch: Vec<(NetId, Touch)>, ambient_c: f64| {
            if !touch.is_empty() || ambient_c != usual_c {
                all.push(Trial { what: what.into(), touch, ambient_c });
            }
        };
        let loads = nets.iter().filter_map(|(net, _, n, was)| {
            let more = n.amps? - was.amps?;
            let volts = d.nets[*net].volts.unwrap_or(was.high);
            (more > 0.0).then_some((*net, Touch::Load(more * TAKES_MORE, volts * WORKS_FROM)))
        });
        add("with what flows through it in the machine", loads.collect(), usual_c);
        let high = nets.iter().filter(|(.., n, was)| n.high > was.high).map(|(net, _, n, was)| (*net, Touch::Hold(n.high, ohms(was))));
        add("with the highest voltages of the machine", high.collect(), usual_c);
        let low = nets.iter().filter(|(.., n, was)| n.low < was.low).map(|(net, _, n, was)| (*net, Touch::Hold(n.low, ohms(was))));
        add("with the lowest voltages of the machine", low.collect(), usual_c);
        if need.coldest < self.range.coldest {
            add("as cold as the machine", Vec::new(), need.coldest);
        }
        if need.warmest > self.range.warmest {
            add("as warm as the machine", Vec::new(), need.warmest);
        }
        all
    }

    /// Plays the board alone in full and in the small form with what it met in the machine. Where both do the same the form holds for that as
    /// well; `Err` is why it does not.
    fn stretch(&mut self, need: &Range, ctx: &mut Context) -> Result<Result<(), String>, Diags> {
        let Form { place, sound: s, .. } = &*self;
        let d = &s.design;
        let Some(sc) = d.scenarios.iter().filter(|sc| !small::too_long(sc)).min_by(|a, b| a.duration.total_cmp(&b.duration)) else {
            return Ok(Err(format!("`{place}` has no scenario that is short enough")));
        };
        if nihilo_native::small::bridged(d) {
            return Ok(Err(format!("`{place}` drives a motor, and only its own scenarios say how good its small form is")));
        }
        let trials = self.trials(need, sc.ambient_c);
        let stories: Vec<Scenario> = trials.iter().map(|t| Scenario { ambient_c: t.ambient_c, ..sc.clone() }).collect();
        let held = |t: &Trial| {
            let (mut d, mut loads) = (d.clone(), Vec::new());
            for (net, touch) in &t.touch {
                match touch {
                    Touch::Load(amps, from) => loads.push((*net, load(&mut d, *net, *amps, *from))),
                    Touch::Hold(volts, ohms) => hold(&mut d, *net, *volts, *ohms),
                }
            }
            (d, loads)
        };
        let (boards, loads): (Vec<Design>, Vec<Vec<(NetId, PartId)>>) = trials.iter().map(held).unzip();
        let images = building("building what tries the boards", &mut ctx.watch(), || {
            let firmware = build_firmware(&s.project, d)?;
            let both = |d: &Design| Ok([build_with(&s.project, d, &firmware)?, build(&s.project, d, &firmware)?]);
            boards.iter().map(both).collect::<Result<Vec<[Image; 2]>, Diags>>()
        })?;
        let options = RunOptions { frames_every: Some(LOOK), readings: true, ..RunOptions::default() };
        let mut play = |small: usize, which: &[usize], fidelity: Fidelity| -> Result<Vec<SimReport>, Diags> {
            let names: Vec<String> = which.iter().map(|i| format!("{place} {}", trials[*i].what)).collect();
            let long: Vec<(&str, f64)> = names.iter().map(|n| (n.as_str(), sc.duration)).collect();
            let run = |i: usize, at: At| {
                let (d, story) = (&boards[which[i]], &stories[which[i]]);
                let how = SessionOptions { fidelity, nodes: story.nodes, chain: story.chain };
                run_while(&mut Session::start(&images[which[i]][small], d, &how)?, d, story, &options, &Moves::default(), at)
            };
            let all = side_by_side(&long, run, |_| News::Far("played".into()), &mut ctx.watch())?;
            Ok(all.into_iter().collect::<Result<_, Diag>>()?)
        };
        let all: Vec<usize> = (0..trials.len()).collect();
        let (whole, form) = (play(0, &all, Fidelity::Fast)?, play(1, &all, Fidelity::Fast)?);
        let wrong = |i: usize, fine: Option<&SimReport>| {
            judged(&boards[i], &Runs { full: &whole[i], small: &form[i], fine, later: &[], later_fine: &[], beside: &[], quiet: None })
                .wrong
        };
        let doubtful: Vec<usize> = all.iter().copied().filter(|i| !wrong(*i, None).is_empty()).collect();
        let fine = if doubtful.is_empty() { Vec::new() } else { play(0, &doubtful, final_word(d))? };
        for (i, fine) in doubtful.iter().zip(&fine) {
            if let Some(why) = wrong(*i, Some(fine)).first() {
                return Ok(Err(format!("{}, alone, the small form of `{place}` is not the same as the board: {why}", trials[*i].what)));
            }
        }
        let been = |i: usize| {
            let mut range = Range::of_run(&boards[i], &stories[i], &form[i]);
            // Not the end of a lead that only the trial has.
            range.nets.retain(|name, _| self.range.nets.contains_key(name));
            for (net, part) in &loads[i] {
                // What a small form says is taken lacks what has flowed evenly since its last change. The full run has the load itself, and
                // what flows at the end has not pulled the supply down.
                let end = whole[i].nodes.iter().filter_map(|n| n.end.as_ref()?.amps.get(*part).copied()).reduce(f64::min);
                if let (Some(amps), Some(span)) = (end, range.nets.get_mut(&d.nets[*net].name)) {
                    span.amps = span.amps.map(|was| was.max(amps));
                }
            }
            range
        };
        let range = all.iter().map(|i| been(*i)).fold(self.range.clone(), Range::and);
        self.trials += all.len();
        self.range = range;
        Ok(Ok(()))
    }
}

impl Between {
    /// The inner `Err` is why the boards have to be played in full.
    pub fn new(root: &Path, c: &CompiledMachine, m: &Machine, ctx: &mut Context) -> Result<Result<Between, String>, Diags> {
        let mut forms = Vec::new();
        for (used, d) in c.devices.iter().zip(&m.designs) {
            forms.push(match bare(d) {
                true => None,
                false => match Form::new(&used.project, &used.place, ctx)? {
                    Ok(form) => Some(form),
                    Err(why) => return Ok(Err(why)),
                },
            });
        }
        let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
        let what = "building the simulator with all boards in their small form";
        let stand = building(what, &mut ctx.watch(), || Stand::small(m, root, &projects))?;
        Ok(Ok(Between { stand, forms }))
    }

    /// The nets of a unit whose form has been tried, by their names there and in the machine.
    fn nets(&self, unit: UnitId) -> impl Iterator<Item = (&String, &String)> {
        let whole = &self.stand.whole;
        let d = whole.machine.design(unit);
        let named = (0..d.nets.len()).filter(|net| *net != d.ground);
        named.map(move |net| (&d.nets[net].name, &whole.design.nets[whole.net(unit, net)].name))
    }

    /// Of what a unit did in the machine, by the names of the machine, what its form was not tried with, by its own.
    fn beyond(&self, unit: UnitId, seen: &Range) -> Option<Range> {
        let form = self.forms[self.stand.whole.machine.units[unit].design].as_ref()?;
        let nets = self.nets(unit).filter_map(|(own, there)| Some((own.clone(), *seen.nets.get(there)?))).collect();
        form.range.beyond(&Range { nets, ..*seen })
    }

    /// Why what these runs say does not count: for each what a board met in it with which its small form is not the same as the board. Whatever a
    /// board meets here for the first time is tried with that board alone.
    pub fn void(&mut self, runs: &[(&MachineScenario, &SimReport)], ctx: &mut Context) -> Result<Vec<Option<String>>, Diags> {
        let whole = &self.stand.whole;
        let seen =
            runs.iter().map(|(sc, r)| Ok(Range::of_run(&whole.design, &whole.scenario(sc)?, r))).collect::<Result<Vec<Range>, Diag>>()?;
        let units = whole.machine.units.clone();
        let mut need: Vec<Option<Range>> = self.forms.iter().map(|_| None).collect();
        for (id, unit) in units.iter().enumerate() {
            for more in seen.iter().filter_map(|seen| self.beyond(id, seen)) {
                let all = &mut need[unit.design];
                *all = Some(all.take().map_or(more.clone(), |before| before.and(more)));
            }
        }
        let mut why: Vec<Option<String>> = Vec::new();
        for (form, need) in self.forms.iter_mut().zip(need) {
            why.push(match (form, need) {
                (Some(form), Some(need)) => form.stretch(&need, ctx)?.err(),
                _ => None,
            });
        }
        let void = |seen: &Range| {
            units.iter().enumerate().find_map(|(id, unit)| {
                let left = self.beyond(id, seen)?;
                let form = self.forms[unit.design].as_ref()?;
                let why = why[unit.design].clone().unwrap_or_else(|| "no trial with that board alone came as far".into());
                Some(format!("{}: {why}", form.range.told(&left, &format!("{}/", unit.name))))
            })
        };
        Ok(seen.iter().map(void).collect())
    }

    /// On what a verdict rests that was reached so, and what it leaves out.
    pub fn told(&self, m: &Machine, names: &[&str]) -> Diag {
        let own: Vec<&str> = m.units.iter().filter(|u| !u.defines.is_empty()).map(|u| u.name.as_str()).collect();
        let own = match &own[..] {
            [] => String::new(),
            all => format!("; the program of {} has macros of its own here, and was compared without them", all.join(", ")),
        };
        let (scenarios, trials) = self.forms.iter().flatten().fold((0, 0), |(a, b), f| (a + f.scenarios, b + f.trials));
        let trials = if trials == 0 { String::new() } else { format!(" and in {trials} more with what they met here") };
        let text = format!(
            "{} played with all {} boards in their small form, which was the same as the board in full in all {scenarios} scenarios of the boards{trials}{own}",
            was(names),
            m.units.len(),
        );
        Diag::note("S055", text).help(
            "what the boards say to each other and show is judged. What flows in single parts here, how warm that makes them, a chip that another \
             board keeps half alive (S016), and how far the grounds of two boards are apart is not: `nihilo sim --whole` plays every board in \
             full, however long that takes",
        )
    }
}

fn was(names: &[&str]) -> String {
    let all: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    format!("{} {}", all.join(", "), if all.len() == 1 { "was" } else { "were" })
}

/// That a large scenario is played in full all the same, and why.
pub fn in_full(names: &[&str], why: &str) -> Diag {
    Diag::note("S056", format!("{} played with every board in full, which takes long: {why}", was(names)))
        .help("what `nihilo small` says in the directory of a board decides whether its small form may stand for it")
}

/// That a board left what its small form was tried with.
pub fn left(name: &str, words: &str) -> Diag {
    Diag::note("S045", format!("`{name}` leaves what the small form of a board has been tried with: {words}"))
        .help("it is played with every board in full instead, which takes long, and what is said of it is what that run says")
}

/// Which of the scenarios are played with the boards in their small form, and what to say of the large ones that are not.
pub fn chosen(m: &Machine, scenarios: &[&MachineScenario]) -> (Vec<bool>, Diags) {
    let mut said = Diags::default();
    let mut one = |sc: &&MachineScenario| match beyond(m, sc) {
        _ if !large(m, sc) => false,
        None => true,
        Some(why) => {
            said.push(in_full(&[sc.name.as_str()], &why).at_opt(sc.origin.as_ref()));
            false
        }
    };
    (scenarios.iter().map(&mut one).collect(), said)
}
