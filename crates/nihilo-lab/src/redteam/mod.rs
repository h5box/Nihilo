//! Attacks the device before the world does. What can be attacked is derived from
//! the [`Design`]; whether a device survives is judged by its own scenarios and by
//! the datasheets of its parts.

mod acts;
pub(crate) mod attack;
pub(crate) mod bench;
mod blind;
pub(crate) mod cable;
mod chargers;
mod cold;
pub(crate) mod device;
mod explain;
mod harm;
mod knobs;
mod listen;
mod lists;
mod loads;
mod mad;
pub(crate) mod moments;
mod narrow;
pub(crate) mod proof;
mod random;
pub mod said;
#[cfg(test)]
mod sample;
mod stand;
mod stop;
mod twice;
mod unseen;
mod whole;
mod wrap;

use crate::Watch;
use crate::crew::{Clock, News, UnderWay};
use crate::kept::{self, Keep, Kept};
use acts::there_and_back;
pub(crate) use attack::TURNED;
use attack::{Attack, Cause, Move, Start};
use bench::{Bench, INTERRUPTED};
use cable::{rewired, with_plugs};
use device::{Knob, Surface};
use lists::{CATEGORIES, Clamp, Facts};
use nihilo_ir::*;
use nihilo_lang::{Project, closest, describe};
use nihilo_native::{Firmware, build_firmware, build_with};
use proof::{OFFSETS, Proof, about, edges, subject};
use serde::Serialize;
use serde_json::Value;
use stand::{BRIEF, Stand};
use std::collections::{BTreeMap, BTreeSet};
use std::thread;
use std::time::Instant;
use stop::Cut;
use whole::Lookers;
use wrap::{Wrapped, wrapped};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedteamOptions {
    pub seed: u64,
    /// Names or categories; all when empty.
    pub only: Vec<String>,
}

impl Default for RedteamOptions {
    fn default() -> Self {
        RedteamOptions { seed: 1, only: Vec::new() }
    }
}

pub fn redteam(p: &Project, d: &Design, o: &RedteamOptions, w: &mut Watch) -> Result<RedteamReport, Diags> {
    redteam_kept(p, d, o, &Keep::new(&Kept::nowhere(), String::new()), w)
}

/// The same, but what single attacks showed goes into `store` at once and is taken from there.
pub fn redteam_kept(p: &Project, d: &Design, o: &RedteamOptions, keep: &Keep, w: &mut Watch) -> Result<RedteamReport, Diags> {
    if let Some(unable) = d.one_ground_only("`redteam`") {
        return Err(unable.into());
    }
    let started = Instant::now();
    // Firmware gone mad needs neither the device's own firmware nor a scenario that judges it.
    let names = mad::names(d);
    let others: Vec<String> = o.only.iter().filter(|x| *x != mad::CATEGORY && !names.contains(x)).cloned().collect();
    let mad_alone = !o.only.is_empty() && others.is_empty();
    if mad_alone && names.is_empty() {
        let help = "write what has to hold whatever happens, `safety { temperature glove ..45C }`; `nihilo explain language`, \
                    \"When a part breaks\", shows how";
        return Err(Diag::error("E040", "the device promises nothing that firmware gone mad could break").help(help).into());
    }
    let mut report = if mad_alone { nothing() } else { world(p, d, &RedteamOptions { only: others, ..o.clone() }, keep, w)? };
    if o.only.is_empty() || names.iter().any(|name| mad::wanted(o, name)) {
        for (result, seconds) in mad::gone(p, d, o, keep, w)? {
            report.attacks.push(result);
            report.seconds += seconds;
        }
    }
    if o.only.is_empty() {
        report.attacks.last_mut().into_iter().for_each(|a| a.findings.extend(mad::untried(d)));
    }
    if names.is_empty() && o.only.iter().any(|x| x == mad::CATEGORY) {
        report.nothing_of.push(mad::CATEGORY.into());
    }
    report.host_seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

fn nothing() -> RedteamReport {
    RedteamReport {
        attacks: Vec::new(),
        seconds: 0.0,
        host_seconds: 0.0,
        judged_by: None,
        judged_seconds: 0.0,
        passed_over: Vec::new(),
        after_power_up: Vec::new(),
        at_work: Vec::new(),
        nothing_of: Vec::new(),
    }
}

/// What the world does to the device.
fn world(p: &Project, d: &Design, o: &RedteamOptions, keep: &Keep, w: &mut Watch) -> Result<RedteamReport, Diags> {
    let cancel = w.cancel;
    w.say("building the device");
    let firmware = build_firmware(p, d)?;
    let surface = Surface::of(d);
    let wired = with_plugs(d, surface.feeds.iter().map(|f| f.pin));
    let image = build_with(p, &wired, &firmware)?;
    let bench = |nodes, chain| Bench::new(wired.clone(), image.clone(), nodes, chain, cancel);
    let device = format!("{} {} {} {}", image.hash, kept::beside_firmware(&kept::circuit(d)), o.seed, shelf(p, d));
    let wanted = Wanted { only: Some(&o.only), store: keep.store, device };
    let mut crew = Crew::gather(p, &wired, surface, &bench, &firmware, o.seed, w)?;
    // Whoever was interrupted goes on there, and one attack is one attack in every list.
    let judged = |crew: &Crew, late: Option<&Wrapped>, a: &Attack, recorded: bool| {
        let more: Vec<&str> = crew.more.iter().filter(|_| a.speaks).map(|sc| sc.name.as_str()).collect();
        let own = late.filter(|_| a.cause == Cause::Clock).map_or("", |c| c.hash.as_str());
        let name = kept::name(&[&wanted.device, own, &format!("{recorded} {more:?} {a:?}")]);
        if let Some((mut r, seconds, whose)) = keep.store.get::<(AttackResult, f64, Vec<Option<PartId>>)>(&name) {
            keep.count(1, 1);
            kept::put_back(d, &mut r.findings, &whose);
            return Ok((r, seconds));
        }
        keep.count(0, 1);
        let (r, seconds) = crew.judge(a, recorded)?;
        keep.store.put(&name, &(&r, seconds, kept::whose(d, &r.findings)));
        Ok((r, seconds))
    };
    // What kills most is heard of at once, and reported in its place. What the other scenarios are like takes as long as
    // they are, and it does not matter to a spark.
    let early: Vec<Attack> = picked(crew.facts.attacks(), &o.only).into_iter().filter(Attack::stands_alone).collect();
    let mut done: BTreeMap<String, (AttackResult, f64)> = BTreeMap::new();
    // A few that are asked for come with waves, and a whole set is never so small.
    if early.len() > RECORDED || o.only.is_empty() && !early.is_empty() {
        crew = crew.ready(&bench, &early, w)?;
        w.say(crew.begins(&format!("{} attacks that are cheap and often deadly", early.len())));
        let results = w.each_named("attacks", &early, |a| a.name.clone(), |a| judged(&crew, None, a, false), news(early.len()))?;
        for (a, r) in early.iter().zip(results) {
            done.insert(format!("{a:?}"), r?);
        }
    }
    // A name that is wrong is told before anything long is played. Loads of other scenarios are not known yet.
    let names: Vec<String> = o.only.iter().filter(|o| !o.contains(" while ")).cloned().collect();
    let mut known = crew.facts.attacks();
    known.push(wrap::attack(crew.scenario.duration));
    select(known, &names)?;
    if crew.is_asked_for_more(&o.only) {
        let whole = makes_devices(&o.only);
        if whole || crew.facts.pieces().any(|k| turns(&o.only, k)) {
            w.say("building the device as it is written");
            let (sc, image) = (&crew.scenario, build_with(p, d, &firmware)?);
            crew.main.plain = Some(Bench::new(d.clone(), image, sc.nodes, sc.chain.filter(|_| sc.nodes > 1), cancel));
        }
        crew.look_around(&wanted, w)?;
    }
    let mut attacks = crew.facts.attacks();
    let late = if crew.mute.is_none() { wrapped(p, d, &firmware, &crew.scenario)? } else { None };
    attacks.extend(late.iter().map(|_| wrap::attack(crew.scenario.duration)));
    let attacks = select(attacks, &o.only)?;
    let late = late.filter(|_| attacks.iter().any(|a| a.cause == Cause::Clock));
    let judges = |name: &Option<String>| crew.plugged.iter().map(|(_, s)| &s.proof.scenario).find(|sc| name.as_ref() == Some(&sc.name));
    let mut judged_by: Vec<Scenario> = vec![crew.scenario.clone()];
    judged_by.extend(attacks.iter().filter(|a| a.rewires).filter_map(|a| judges(&a.measure)).cloned());
    judged_by.dedup_by(|a, b| a.name == b.name);
    let other = attacks.iter().any(|a| a.rewires).then(|| (crew.facts.surface.clone(), judged_by));
    let mut crew = thread::scope(|s| {
        // That is another device, and neither has to wait for the other.
        let other = other.map(|(surface, scenarios)| {
            let (firmware, wired) = (&firmware, rewired(&wired, &surface.feeds));
            s.spawn(move || {
                let image = build_with(p, &wired, firmware)?;
                let bench = |nodes, chain| Bench::new(wired.clone(), image.clone(), nodes, chain, cancel);
                let look = |sc: &Scenario| first_look(&wired, &surface, &bench, sc, &mut Watch { progress: &mut |_| {}, cancel });
                scenarios.iter().map(look).collect::<Result<Vec<_>, Diags>>()
            })
        });
        let crew = crew.ready(&bench, &attacks, w);
        let waited = w.waits("watching the device with the wires of its supply exchanged", || {
            other.map(|c| c.join().expect("a run does not panic")).transpose()
        });
        let (crew, other) = (crew?, waited?);
        let late = late.as_ref().map(|c: &Wrapped| c.stand(p, &crew.main, cancel, w)).transpose()?;
        Ok::<_, Diags>(Crew { rewired: other?.unwrap_or_default(), late, ..crew })
    })?;

    let total = attacks.len();
    let recorded = total <= RECORDED && done.is_empty();
    let left: Vec<usize> = order(&attacks).into_iter().filter(|i| !done.contains_key(&format!("{:?}", attacks[*i]))).collect();
    if !left.is_empty() {
        let what = if left.len() < total { format!("{} more attacks", left.len()) } else { format!("{total} attacks") };
        w.say(crew.begins(&what));
    }
    let results = w.each_named(
        "attacks",
        &left,
        |i| attacks[*i].name.clone(),
        |i| judged(&crew, late.as_ref(), &attacks[*i], recorded),
        news(left.len()),
    )?;
    let mut results: Vec<_> = left.into_iter().zip(results).collect();
    let known = attacks.iter().enumerate().filter_map(|(i, a)| Some((i, Ok(done.remove(&format!("{a:?}"))?))));
    results.extend(known);
    results.sort_by_key(|(i, _)| *i);
    let mut report = RedteamReport {
        attacks: Vec::new(),
        seconds: 0.0,
        host_seconds: 0.0,
        judged_by: crew.mute.is_none().then(|| crew.scenario.name.clone()),
        judged_seconds: if crew.mute.is_none() { crew.scenario.duration } else { 0.0 },
        passed_over: std::mem::take(&mut crew.passed_over),
        after_power_up: if crew.mute.is_none() { crew.main.proof.after_power_up() } else { Vec::new() },
        at_work: std::mem::take(&mut crew.facts.elsewhere),
        nothing_of: nothing_of(&attacks, &o.only),
    };
    for (_, r) in results {
        let (result, seconds) = r?;
        report.attacks.push(result);
        report.seconds += seconds;
    }
    crew.blame(&attacks, &mut report.attacks, w)?;
    report.attacks.last_mut().into_iter().for_each(|a| {
        a.findings.extend(explain::untried(&crew.facts.untried));
        let judges = crew.stands().filter(|_| crew.mute.is_none());
        a.findings.extend(listen::told(judges.flat_map(|s| std::iter::once(&s.proof).chain(&s.others))));
    });
    let surface = &crew.facts.surface;
    // Without a contact there is no spark that could say what was not struck.
    let sparks = o.only.is_empty() || o.only.iter().any(|x| x == FIRST);
    let teller = report.attacks.iter().position(|a| a.category == "esd").or(sparks.then_some(0));
    if let Some(a) = teller.and_then(|i| report.attacks.get_mut(i)) {
        a.findings.extend(explain::untouched(&surface.spared));
    }
    let holds = |a: &AttackResult| a.category == "bus";
    if crew.mute.is_none() && report.attacks.iter().any(holds) {
        let all = blind::look(&crew.main, &surface.buses, &report.at_work, w)?;
        report.attacks.iter_mut().rfind(|a| holds(a)).into_iter().for_each(|a| a.findings.extend(blind::told(crew.facts.d, &all)));
    }
    let asked = |k: &Knob| turns(&o.only, k) || crew.facts.is_of_a_piece(k) && makes_devices(&o.only);
    if crew.facts.told().chain(crew.facts.pieces()).any(asked) {
        let cold = if crew.mute.is_none() { cold::look(&crew.main, &crew.facts, asked, w)? } else { Vec::new() };
        report.attacks.last_mut().into_iter().for_each(|a| {
            a.findings.extend(explain::unasked(surface));
            a.findings.extend(explain::unseen(&crew.facts.unseen));
            a.findings.extend(explain::not_played(&crew.facts.unseen));
            a.findings.extend(explain::beyond(&unseen::beyond(&crew.facts, asked)));
            a.findings.extend(cold.iter().cloned());
        });
    }
    Ok(report)
}

/// An attack that can be asked for by its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub kind: String,
    pub name: String,
    /// Among those that [`FIRST`] stands for.
    pub first: bool,
    /// Why it cannot be made on this device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impossible: Option<String>,
}

/// What is told while so many attacks are made.
fn news(total: usize) -> impl FnMut(usize, &Result<(AttackResult, f64), Diag>, &UnderWay) -> Option<News> {
    let mut clock = Clock::new(total);
    move |done, r, under| {
        let (r, _) = r.as_ref().ok()?;
        // Whoever has to repair it need not wait for the end.
        if r.verdict > r.tolerated {
            let why = r.findings.iter().find(|f| f.is_error()).map_or(String::new(), |f| format!(": {} {}", f.code, f.message));
            return Some(News::Heard(format!("{done}/{total} attacks{}, {} has failed{why}", clock.left(done, under), r.name)));
        }
        clock.strikes(done, 20).then(|| News::Far(format!("{done}/{total} attacks{}, last {}", clock.left(done, under), r.name)))
    }
}

/// All attacks on this device in the order of the report, and none of them made. The device has to run
/// for it nevertheless: when its bus is busy shows only then.
pub fn attacks(p: &Project, d: &Design, seed: u64, w: &mut Watch) -> Result<Vec<Listed>, Diags> {
    if let Some(unable) = d.one_ground_only("`redteam`") {
        return Err(unable.into());
    }
    let cancel = w.cancel;
    let firmware = build_firmware(p, d)?;
    let surface = Surface::of(d);
    let wired = with_plugs(d, surface.feeds.iter().map(|f| f.pin));
    let image = build_with(p, &wired, &firmware)?;
    let bench = |nodes, chain| Bench::new(wired.clone(), image.clone(), nodes, chain, cancel);
    let wanted = Wanted { only: None, store: &Kept::nowhere(), device: String::new() };
    let mut crew = Crew::gather(p, &wired, surface, &bench, &firmware, seed, w)?;
    crew.look_around(&wanted, w)?;
    let listed = |a: Attack| Listed { kind: a.category.to_string(), name: a.name, first: a.first, impossible: a.impossible };
    let mad = mad::names(d).into_iter().map(|name| Listed { kind: mad::CATEGORY.into(), name, first: false, impossible: None });
    Ok(crew.facts.attacks().into_iter().map(listed).chain(mad).collect())
}

/// Asks for those that are cheap, common and often deadly: a spark into each contact, wires that slip to
/// the contact beside, a supply the wrong way round.
pub const FIRST: &str = "first";

/// So many attacks come with waves.
const RECORDED: usize = 3;

/// What is asked for, for whoever would only look for that. None if nothing but names is.
struct Wanted<'o> {
    only: Option<&'o [String]>,
    store: &'o Kept,
    /// Name of the device and its program, for what is kept.
    device: String,
}

/// Whether an attack that is asked for may turn this knob alone.
fn turns(only: &[String], k: &Knob) -> bool {
    let start = format!("stimulus {} ", k.name);
    only.is_empty() || only.iter().any(|o| o == "stimulus" || o.starts_with(&start))
}

/// Whether whole devices of other pieces are among what is asked for.
fn makes_devices(only: &[String]) -> bool {
    only.is_empty() || only.iter().any(|o| o.starts_with("tolerance"))
}

/// The kinds among what is asked for of which these attacks have none.
fn nothing_of(all: &[Attack], only: &[String]) -> Vec<String> {
    let is_kind = |o: &&String| *o == FIRST || CATEGORIES.contains(&o.as_str());
    let has = |o: &str| all.iter().any(|a| a.category == o || o == FIRST && a.first);
    only.iter().filter(is_kind).filter(|o| !has(o)).cloned().collect()
}

fn picked(mut all: Vec<Attack>, only: &[String]) -> Vec<Attack> {
    all.retain(|a| only.is_empty() || only.iter().any(|o| *o == a.name || o == a.category || (o == FIRST && a.first)));
    for a in &mut all {
        a.moves.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    all
}

/// Those that are asked for, in the order of the list.
fn select(all: Vec<Attack>, only: &[String]) -> Result<Vec<Attack>, Diags> {
    let mut diags = Diags::default();
    for wanted in only {
        if wanted == FIRST || CATEGORIES.contains(&wanted.as_str()) || all.iter().any(|a| a.name == *wanted) {
            continue;
        }
        let names = CATEGORIES.into_iter().chain([mad::CATEGORY, FIRST]).chain(all.iter().map(|a| a.name.as_str()));
        let meant = closest(wanted, names).map_or(String::new(), |c| format!("did you mean `{c}`? "));
        let help = format!(
            "{meant}kinds of attacks: {FIRST}, {}, {}; `nihilo redteam --list` names every single one",
            CATEGORIES.join(", "),
            mad::CATEGORY
        );
        diags.push(Diag::error("E040", format!("there is no attack `{wanted}` on this device")).help(help));
    }
    if !diags.0.is_empty() {
        return Err(diags);
    }
    Ok(picked(all, only))
}

/// The one in which attacks are made: what is cheap and often deadly before everything else.
fn order(attacks: &[Attack]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..attacks.len()).collect();
    order.sort_by_key(|i| !attacks[*i].first);
    order
}

/// The devices everything is tried on.
struct Crew<'a> {
    facts: Facts<'a>,
    main: Stand<'a>,
    /// Scenarios that say something the usual one does not.
    more: Vec<&'a Scenario>,
    /// Those that only show what a stimulus does, and judge that.
    shown: Vec<&'a Scenario>,
    /// Those of them with other numbers of devices.
    others: Vec<Stand<'a>>,
    /// With more in its cables.
    rewired: Vec<Stand<'a>>,
    /// For what happens to a feed that is away in the usual scenario: one in which it is there.
    plugged: Vec<(String, Stand<'a>)>,
    /// Whose clock begins anew.
    late: Option<Stand<'a>>,
    /// The one that most attacks are judged by.
    scenario: Scenario,
    /// Those that say more and are not that one.
    passed_over: Vec<PassedOver>,
    /// Why nobody can say whether the device works.
    mute: Option<Diag>,
}

impl<'a> Crew<'a> {
    fn gather(
        p: &Project,
        d: &'a Design,
        mut surface: Surface,
        bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>,
        firmware: &[Firmware],
        seed: u64,
        w: &mut Watch,
    ) -> Result<Crew<'a>, Diags> {
        chargers::learn(d, &mut surface, bench, w)?;
        let ranked = ranking(d);
        let (mut main, mut mute, mut useless) = (None, None, Vec::new());
        let notices = |stand: &Stand, w: &mut Watch| -> Result<bool, Diags> {
            Ok(w.waits("looking whether the scenario notices that the firmware stands still", || stand.notices_firmware())??)
        };
        for sc in &ranked {
            w.say(format!("watching the undisturbed device in scenario `{}`, {} s long", sc.name, sc.duration));
            let stand = first_look(d, &surface, bench, sc, w)?;
            if stand.proof.tells(&stand.proof.again) && (firmware.is_empty() || notices(&stand, w)?) {
                main = Some(stand);
                break;
            }
            useless.push(sc.name.as_str());
        }
        // Some devices only work again as the scenario expects once somebody did the same again.
        for sc in ranked.iter().filter_map(|sc| there_and_back(d, sc)) {
            if main.is_some() {
                break;
            }
            w.say(format!("watching whether scenario `{}` undoes itself", sc.name));
            let stand = first_look(d, &surface, bench, &sc, w)?;
            if stand.proof.tells(&stand.proof.again) && (firmware.is_empty() || notices(&stand, w)?) {
                main = Some(stand);
            }
        }
        if main.is_none() {
            mute = Some(explain::mute(d));
            let silent = silent(d);
            main = Some(first_look(d, &surface, bench, ranked.first().copied().unwrap_or(&silent), w)?);
        }
        let Some(main) = main else { return Err(Diag::error("S020", "no device").into()) };
        let scenario = d.scenarios.iter().find(|s| s.name == main.proof.scenario.name).cloned().unwrap_or_else(|| silent(d));
        let passed_over = if mute.is_none() { passed_over(d, &scenario, &useless) } else { Vec::new() };
        let plugged = if mute.is_none() { chargers::plugged_in(d, &surface, &main.proof, &ranked, bench, w)? } else { Vec::new() };
        let mut facts = Facts {
            d,
            seconds: main.proof.seconds(),
            idle: 0.0,
            busy: None,
            moments: Vec::new(),
            cuts: Vec::new(),
            blackout: Cut::default(),
            events: Vec::new(),
            commands: commands(d, firmware),
            resistors: resistors(p, d),
            clamps: clamps(p),
            pressed: Vec::new(),
            surface: Surface { feeds: main.feeds().to_vec(), ..surface.found_by(d, &scenario) },
            elsewhere: Vec::new(),
            plugged: Vec::new(),
            unseen: Vec::new(),
            lookers: Vec::new(),
            played: Vec::new(),
            untried: Vec::new(),
            seed,
        };
        facts.plugged = plugged.iter().map(|(feed, stand)| (feed.clone(), stand.proof.scenario.name.clone())).collect();
        let mut crew = Crew {
            facts,
            main,
            more: Vec::new(),
            shown: Vec::new(),
            others: Vec::new(),
            plugged,
            rewired: Vec::new(),
            late: None,
            scenario,
            passed_over,
            mute,
        };
        crew.choose_more(&ranked);
        w.say("looking for the moments at which an attack hurts most");
        w.waits("looking for the moments at which an attack hurts most", || crew.observe())??;
        Ok(crew)
    }

    /// Whether an attack that is asked for has to do with what other scenarios do. Asked for alone it is judged as among all.
    fn is_asked_for_more(&self, only: &[String]) -> bool {
        let all = self.facts.attacks();
        // Those on a load that only another scenario switches on are not in this list yet.
        let known = |o: &String| o == FIRST || all.iter().any(|a| a.name == *o || a.category == o && o != "power-loss");
        let all_known = !only.is_empty() && only.iter().all(known);
        !all_known || picked(all, only).iter().any(|a| a.speaks || matches!(a.category, "stimulus" | "bus" | "tolerance"))
    }

    /// What is at work and what is noticed in the other scenarios alone. Each of them is played for that.
    fn look_around(&mut self, wanted: &Wanted, w: &mut Watch) -> Result<(), Diags> {
        if self.mute.is_some() {
            return Ok(());
        }
        let ranked = ranking(self.facts.d);
        self.facts.elsewhere = loads::elsewhere(&self.main, &self.scenario, w)?;
        let asked = |k: &&Knob| wanted.only.is_some_and(|only| turns(only, k));
        let knobs: Vec<&Knob> = self.facts.told().filter(asked).collect();
        let finds = |k: &Knob| kept::name(&[&wanted.device, &self.scenario.name, &format!("unseen {k:?}")]);
        let mut unseen = unseen::look(&self.main, &knobs, &ranked, &finds, wanted.store, w)?;
        let whole = wanted.only.is_some_and(makes_devices);
        let mine: Vec<&Knob> = self.facts.pieces().filter(|k| whole || asked(k)).collect();
        if !mine.is_empty() {
            let name = kept::name(&[&wanted.device, &self.scenario.name, &format!("pieces {mine:?}")]);
            let found = match wanted.store.get::<Lookers>(&name) {
                Some(known) => known,
                None => {
                    let found = whole::lookers(&self.main, &mine, w)?;
                    wanted.store.put(&name, &found);
                    found
                }
            };
            unseen.extend(found.unseen(&mine));
            (self.facts.lookers, self.facts.untried) = (found.names, found.untried);
        }
        if whole {
            let others = self.facts.attacks().iter().map(|a| a.length).sum();
            (self.facts.played, self.facts.untried) = whole::played(&self.main, &self.facts.lookers, others);
        }
        self.facts.unseen = unseen;
        let new = |more: &[&Scenario], sc: &Scenario| more.iter().all(|m| m.name != sc.name);
        for sc in ranked.iter().filter(|sc| self.facts.elsewhere.iter().any(|x| x.scenario == sc.name)) {
            if new(&self.more, sc) {
                self.more.push(sc);
            }
        }
        let shows = |sc: &Scenario| self.facts.unseen.iter().filter_map(|u| u.shown_by.as_ref()).any(|x| x.name == sc.name);
        self.shown = ranked.iter().filter(|sc| shows(sc) && new(&self.more, sc)).copied().collect();
        self.main.aside = self.shown.iter().map(|sc| sc.name.clone()).collect();
        Ok(())
    }

    /// Every one by which some attack is judged.
    fn stands(&self) -> impl Iterator<Item = &Stand<'a>> {
        let others = self.others.iter().chain(self.plugged.iter().map(|(_, stand)| stand)).chain(&self.rewired).chain(&self.late);
        std::iter::once(&self.main).chain(others)
    }

    /// The first word about so many attacks.
    fn begins(&self, what: &str) -> String {
        let sc = &self.scenario;
        match &self.mute {
            None => format!("{what}; scenario `{}`, {} s long, is the judge of most", sc.name, sc.duration),
            // Whoever has to repair this first need not wait for the end.
            Some(why) => format!("{what}, but {}", why.message),
        }
    }

    /// Scenarios that look at something the first one does not.
    fn choose_more(&mut self, ranked: &[&'a Scenario]) {
        let d = self.facts.d;
        let mut covered = subjects(d, &self.scenario);
        let usual = self.scenario.clone();
        self.note_buttons(&usual);
        for sc in ranked.iter().filter(|s| s.name != usual.name) {
            let mine = subjects(d, sc);
            if mine.iter().any(|s| !covered.contains(s)) {
                covered.extend(mine);
                self.note_buttons(sc);
                self.more.push(sc);
            }
        }
    }

    fn note_buttons(&mut self, sc: &Scenario) {
        let touched = subjects(self.facts.d, sc);
        for b in &self.facts.surface.buttons {
            if touched.contains(&finger(b.part)) && !self.facts.pressed.iter().any(|(part, ..)| *part == b.part) {
                self.facts.pressed.push((b.part, sc.name.clone(), sc.duration));
            }
        }
    }

    /// The same device in a scenario that is played as it is written, and what is different in it, if anything is.
    fn in_another(&self, a: &Attack, name: &str) -> Option<(Attack, &'a Scenario, Vec<Move>)> {
        let sc = self.facts.d.scenarios.iter().find(|sc| sc.name == name)?;
        let moves = whole::moves(a, sc, &self.facts.surface.feeds);
        let b = Attack { measure: Some(sc.name.clone()), length: sc.duration, speaks: false, ..a.clone() };
        (!moves.is_empty()).then_some((b, sc, moves))
    }

    /// Finds out what an undisturbed device makes of the other scenarios.
    fn learn_more(&mut self, bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>, w: &mut Watch) -> Result<(), Diags> {
        let (d, surface) = (self.facts.d, &self.facts.surface);
        let row = |sc: &Scenario| (sc.nodes, sc.chain.filter(|_| sc.nodes > 1));
        let (same, different): (Vec<_>, Vec<_>) =
            self.more.iter().chain(&self.shown).partition(|sc| row(sc) == (self.main.bench.nodes, self.main.bench.chain));
        for sc in different {
            self.others.push(first_look(d, surface, bench, sc, w)?);
        }
        let proofs: Vec<Proof> = same.into_iter().map(|sc| Proof::new(d, sc, &surface.feeds)).collect();
        if !proofs.is_empty() {
            self.main.others = self.main.learn(proofs, &OFFSETS[1..2], w)?;
        }
        Ok(())
    }

    /// Finds the moments that hurt. Runs that do not follow from each other are made side by side.
    fn observe(&mut self) -> Result<(), Diags> {
        let (d, main, facts) = (self.facts.d, &self.main, &mut self.facts);
        let nets: Vec<NetId> = facts.surface.buses.iter().flat_map(|b| [b.sda, b.scl]).collect();
        let rails: Vec<NetId> = device::rails(d).map(|(net, ..)| net).collect();
        let (seconds, every) = (facts.seconds, [&nets[..], &rails[..]].concat());
        let (traffic, start) = thread::scope(|s| {
            let start = s.spawn(|| main.watch(Start::Starting(0.0), seconds, &every, &[]));
            (main.watch(Start::Working(0.0), seconds, &nets, &[]), start.join().expect("a run does not panic"))
        });
        let (traffic, start) = (traffic?, start?);
        facts.idle = moments::quiet(&facts.surface.buses, &traffic, facts.seconds);
        facts.moments = facts.surface.buses.iter().map(|b| moments::hurts(b, &traffic)).collect();
        // Best while a part talks: it may be left holding the line.
        let data = || facts.moments.iter().flatten().filter(|m| m.phase == "data");
        facts.busy = data().find(|m| m.what.ends_with("read")).or_else(|| data().next()).map(|m| m.at);

        facts.events = moments::events(d, &start, &rails);
        facts.events.extend(facts.surface.buses.iter().filter_map(|b| Some(moments::hurts(b, &start).first()?.at)));
        let start = Start::Working(facts.busy.unwrap_or(facts.idle));
        let cut = |out: Vec<Move>, known: &[Cut]| Cut::of(main, &facts.surface, out, start, &traffic, known);
        let cuts = thread::scope(|s| {
            let runs: Vec<_> = facts.surface.feeds.iter().map(|f| s.spawn(|| cut(vec![f.pull()], &[]))).collect();
            runs.into_iter().map(|r| r.join().expect("a run does not panic")).collect::<Result<Vec<_>, _>>()
        })?;
        let all = facts.surface.unplug(d, true);
        // One cable is dealt with already.
        let blackout = if cuts.is_empty() || all.len() == 1 { Cut::default() } else { cut(all, &cuts)? };
        (facts.cuts, facts.blackout) = (cuts, blackout);
        Ok(())
    }

    /// Takes snapshots at all moments at which the attacks begin.
    fn ready(mut self, bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>, attacks: &[Attack], w: &mut Watch) -> Result<Crew<'a>, Diags> {
        if attacks.iter().any(|a| a.speaks || a.measure.is_some()) {
            self.learn_more(bench, w)?;
        }
        self.main.learn_calm(attacks, w)?;
        for stand in std::iter::once(&mut self.main).chain(self.plugged.iter_mut().map(|(_, stand)| stand)) {
            if !stand.knows_supplies && attacks.iter().any(Attack::is_other_supply) {
                stand.learn_supply(w)?;
            }
        }
        w.say("bringing the device to the moments at which the attacks begin");
        let starts: Vec<Start> = attacks.iter().map(|a| a.start).collect();
        w.waits("bringing the device to the moments at which the attacks begin", || self.main.add_moments(&starts))??;
        // A fine run through the whole history costs too much to repeat it for one attack.
        self.main.keep(starts.into_iter().filter(|s| matches!(s, Start::Working(_))).collect());
        Ok(self)
    }

    /// Everything about one attack, and the seconds simulated for it. Fails only when
    /// nobody waits any more.
    fn judge(&self, a: &Attack, recorded: bool) -> Result<(AttackResult, f64), Diag> {
        let mut out = Judgement { seed: self.facts.seed, at: self.stand_for(a).begins(a), ..Judgement::default() };
        if let Some(why) = &a.impossible {
            out.unknown(explain::not_simulated(self.facts.d, a, &Diag::error("S020", why)));
            return Ok((out.result(a, Vec::new()), 0.0));
        }
        let main = self.stand_for(a);
        out.close = a.is_spark();
        let mut late = 0.0f64;
        for stand in std::iter::once(main).chain(self.others.iter().filter(|_| a.speaks)) {
            if let Some(seen) = out.unless(self.facts.d, a, stand.function(a, Fidelity::Fast))? {
                out.seconds += seen.simulated;
                out.close |= seen.close;
                late = late.max(seen.late);
                out.verdict = out.verdict.max(seen.verdict);
                out.findings.extend(explain::function(&self.facts, a, stand.measure(a), &seen));
                said::join(&mut out.words, seen.words);
            }
        }
        let mut judged_by = a.measure.clone();
        let mut also_in = Vec::new();
        for name in &a.also {
            let Some((b, sc, moves)) = self.in_another(a, name) else { continue };
            let Some((proof, seen, harms)) = out.unless(self.facts.d, &b, main.whole(sc, &moves))? else { continue };
            out.seconds += seen.simulated;
            also_in.push(sc.name.clone());
            let verdict = if harms.is_empty() { seen.verdict } else { Some(Verdict::Damaged) };
            if out.verdict <= Some(a.tolerated()) && verdict > Some(a.tolerated()) {
                judged_by.clone_from(&b.measure);
            }
            out.verdict = out.verdict.max(verdict);
            out.findings.extend(explain::function(&self.facts, &b, &proof, &seen));
            out.findings.extend(harms.iter().map(|o| explain::damage(&self.facts, &b, o)));
            out.findings.extend(explain::broken(&b, &proof));
        }
        if out.close {
            self.harm(a, main, late, &mut out)?;
        }
        if let Some(why) = &self.mute {
            out.unknown(why.clone());
        }
        out.findings.extend(explain::broken(a, main.measure(a)));
        if let Some(own) = out.unless(self.facts.d, a, main.own_loads())? {
            out.findings.extend(own.iter().map(|o| explain::own_load(&self.facts, o)));
        }
        let waves = if recorded {
            out.unless(self.facts.d, a, main.record(a, &self.interesting(a, main.measure(a))))?.unwrap_or_default()
        } else {
            Vec::new()
        };
        let seconds = out.seconds;
        let mut result = AttackResult { judged_by, also_in, ..out.result(a, waves) };
        // Nobody has looked, which is not green and no fault of the device. What failed for another reason still has failed.
        if a.unwatched && result.verdict <= a.tolerated() {
            (result.verdict, result.tolerated) = (Verdict::Unknown, Verdict::Unknown);
        }
        Ok((result, seconds))
    }

    /// What this attack does to the ratings of parts.
    fn harm(&self, a: &Attack, main: &Stand, late: f64, out: &mut Judgement) -> Result<(), Diag> {
        if let Some((loads, simulated)) = out.unless(self.facts.d, a, main.damage(a, late))? {
            out.seconds += simulated;
            let (unknown, loads): (Vec<_>, Vec<_>) = loads.into_iter().partition(|o| harm::is_unknown(&o.load));
            out.findings.extend(unknown.iter().map(|o| explain::nobody_knows(&self.facts, &o.load)));
            if !loads.is_empty() && !explain::is_low_swing(&self.facts, a) {
                out.verdict = Some(Verdict::Damaged);
            }
            out.findings.extend(loads.iter().map(|o| explain::damage(&self.facts, a, o)));
        }
        Ok(())
    }

    /// Where a device of other pieces broke a promise, names the pieces that are enough for
    /// it. One of each kind will do: the others are told together with it.
    fn blame(&self, attacks: &[Attack], results: &mut [AttackResult], w: &mut Watch) -> Result<(), Diags> {
        let mut kinds: Vec<&Value> = Vec::new();
        let mut jobs: Vec<(usize, usize)> = Vec::new();
        for (i, r) in results.iter().enumerate().filter(|(i, _)| attacks[*i].cause == Cause::Pieces) {
            for (k, f) in r.findings.iter().enumerate().filter(|(_, f)| f.code == "R005") {
                let kind = &f.data["missed"];
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                    jobs.push((i, k));
                }
            }
        }
        if jobs.is_empty() {
            return Ok(());
        }
        w.say("looking for the pieces that are to blame");
        let found = w.each_of_few(
            "the pieces to blame",
            &jobs,
            |(i, _)| attacks[*i].name.clone(),
            |(i, k)| self.enough(&attacks[*i], &results[*i].findings[*k]),
        )?;
        for ((i, k), moves) in jobs.into_iter().zip(found) {
            match moves {
                Ok(Some(moves)) => explain::blamed(self.facts.d, &moves, &mut results[i].findings[k]),
                Err(e) if e.code == INTERRUPTED => return Err(e.into()),
                // The finding stands without it.
                Ok(None) | Err(_) => {}
            }
        }
        Ok(())
    }

    /// A few moves of an attack after which the same promise is broken.
    fn enough(&self, a: &Attack, f: &Diag) -> Result<Option<Vec<Move>>, Diag> {
        const MOST: usize = 3;
        let missed: Vec<&str> = f.data["missed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let a = Attack { measure: f.data["scenario"].as_str().map(String::from), speaks: false, ..a.clone() };
        let whole = a.measure.as_ref().filter(|name| a.also.contains(name));
        let fails = |moves: &[(f64, Move)]| {
            if let Some(name) = whole {
                let b = Attack { moves: moves.to_vec(), ..a.clone() };
                let Some((_, sc, moves)) = self.in_another(&b, name) else { return Ok(false) };
                let (_, seen, _) = self.main.whole(sc, &moves)?;
                return Ok(seen.missed.iter().any(|(expected, _)| missed.contains(&expected.as_str())));
            }
            let seen = self.stand_for(&a).function(&Attack { moves: moves.to_vec(), ..a.clone() }, Fidelity::Fast)?;
            Ok(seen.missed.iter().any(|(expected, _)| missed.contains(&expected.as_str())))
        };
        // It may take what happened before that scenario.
        let few = if fails(&a.moves)? { narrow::enough(&a.moves, MOST, fails)? } else { None };
        Ok(few.map(|few| few.into_iter().map(|(_, m)| m).collect()))
    }

    fn stand_for(&self, a: &Attack) -> &Stand<'a> {
        if a.cause == Cause::Clock {
            return self.late.as_ref().unwrap_or(&self.main);
        }
        let shows = |s: &&Stand| a.measure.as_ref().is_some_and(|name| s.proof.scenario.name == *name);
        if a.rewires {
            return self.rewired.iter().find(shows).or(self.rewired.first()).unwrap_or(&self.main);
        }
        if let Cause::Supply { feed } = &a.cause
            && let Some((_, stand)) = self.plugged.iter().find(|(name, _)| name == feed)
        {
            return stand;
        }
        self.others.iter().find(shows).unwrap_or(&self.main)
    }

    /// Nets on which one sees what an attack does, and what comes of it.
    fn interesting(&self, a: &Attack, proof: &Proof) -> Vec<NetId> {
        let d = self.facts.d;
        let surface = &self.facts.surface;
        let mut nets = match &a.cause {
            Cause::Spark { net, .. } | Cause::Wire { net, .. } => self.with_neighbours(*net),
            Cause::Bus { .. } => surface.buses.iter().flat_map(|b| [b.sda, b.scl]).collect(),
            Cause::Serial { terminal } => {
                surface.serials.iter().filter(|s| s.name == *terminal).flat_map(|s| self.with_neighbours(s.net)).collect()
            }
            Cause::Finger { button } => {
                let part = d.part_by_path(button);
                part.into_iter().flat_map(|p| d.parts[p].pins.iter().flatten().copied()).filter(|n| *n != d.ground).collect()
            }
            _ => Vec::new(),
        };
        nets.extend(device::rails(d).map(|(net, ..)| net));
        if a.length >= BRIEF {
            nets.extend(proof.scenario.expects.iter().filter_map(|e| edges(&e.check)));
        }
        let mut seen = Vec::new();
        nets.retain(|n| {
            !seen.contains(n) && {
                seen.push(*n);
                true
            }
        });
        nets
    }

    /// What is behind a resistor.
    fn with_neighbours(&self, net: NetId) -> Vec<NetId> {
        let d = self.facts.d;
        let parts = d.pins_on(net).map(|(r, _)| r.part).filter(|p| d.def(*p).class == PartClass::Resistor);
        let behind = parts.flat_map(|p| d.parts[p].pins.iter().flatten().copied()).filter(|n| *n != net && *n != d.ground);
        std::iter::once(net).chain(behind).collect()
    }
}

/// What is known about an attack so far.
#[derive(Default)]
struct Judgement {
    at: f64,
    /// Of the random attacks.
    seed: u64,
    verdict: Option<Verdict>,
    findings: Vec<Diag>,
    /// Fine tolerances have to decide.
    close: bool,
    seconds: f64,
    words: Vec<Words>,
}

impl Judgement {
    /// Nobody can say that the device survived.
    fn unknown(&mut self, why: Diag) {
        self.verdict = self.verdict.max(Some(Verdict::Unknown));
        self.findings.push(why);
    }

    /// What could not be simulated has not been survived.
    fn unless<T>(&mut self, d: &Design, a: &Attack, r: Result<T, Diag>) -> Result<Option<T>, Diag> {
        match r {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.code == INTERRUPTED => Err(e),
            Err(e) => {
                self.unknown(explain::not_simulated(d, a, &e));
                Ok(None)
            }
        }
    }

    fn result(self, a: &Attack, waves: Vec<Wave>) -> AttackResult {
        let usual = self.seed == RedteamOptions::default().seed;
        let seed = if usual { String::new() } else { format!(" --seed {}", self.seed) };
        AttackResult {
            name: a.name.clone(),
            category: a.category.into(),
            verdict: self.verdict.unwrap_or(Verdict::Unknown),
            tolerated: a.tolerated(),
            judged_by: a.measure.clone(),
            also_in: Vec::new(),
            words: self.words,
            findings: self.findings,
            at: self.at,
            reproduce: format!("nihilo redteam '{}'{seed}", a.name),
            waves,
        }
    }
}

/// A stand for this scenario, with what an undisturbed device makes of it.
fn first_look<'a>(
    d: &Design,
    surface: &Surface,
    bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>,
    sc: &Scenario,
    w: &mut Watch,
) -> Result<Stand<'a>, Diags> {
    let feeds = surface.found_by(d, sc).feeds;
    let proof = Proof::new(d, sc, &feeds);
    let bench = bench(sc.nodes, sc.chain.filter(|_| sc.nodes > 1));
    let mut stand = Stand::told(bench, feeds, proof.clone(), w)?;
    if let Some(learned) = stand.learn(vec![proof], &OFFSETS[1..], w)?.pop() {
        stand.proof = learned;
    }
    Ok(stand)
}

/// Scenarios by how much they say, then by how little they cost.
fn ranking(d: &Design) -> Vec<&Scenario> {
    ranked(d, subject)
}

/// The same, where a promise is about what `counts` says.
fn ranked(d: &Design, counts: fn(&Expectation) -> Option<String>) -> Vec<&Scenario> {
    let mut all: Vec<&Scenario> = d.scenarios.iter().collect();
    all.sort_by(|a, b| {
        let says = |s: &Scenario| all_of(d, s, counts).len();
        let costs = |s: &Scenario| s.duration * s.nodes as f64;
        (b.judge, says(b)).cmp(&(a.judge, says(a))).then(costs(a).total_cmp(&costs(b)))
    });
    all
}

/// Scenarios that came before `chosen` and turned out `useless`, and those that would come
/// before it if every promise counted: whoever wrote one expects to be judged by it.
fn passed_over(d: &Design, chosen: &Scenario, useless: &[&str]) -> Vec<PassedOver> {
    let one = |sc: &Scenario| {
        let kept_by_the_dead = if useless.contains(&sc.name.as_str()) {
            Vec::new()
        } else {
            let dead = sc.expects.iter().filter(|e| about(&e.check).is_some() && e.check.suits_the_dead());
            dead.map(|e| e.text.clone()).collect()
        };
        PassedOver { scenario: sc.name.clone(), kept_by_the_dead }
    };
    let ahead = ranked(d, about).into_iter().take_while(|sc| sc.name != chosen.name);
    let mut all: Vec<PassedOver> = ahead.map(one).filter(|p| !p.kept_by_the_dead.is_empty()).collect();
    all.extend(d.scenarios.iter().filter(|sc| useless.contains(&sc.name.as_str())).map(one));
    all
}

/// What a scenario looks at, and what it does to the device.
fn subjects(d: &Design, sc: &Scenario) -> Vec<String> {
    all_of(d, sc, subject)
}

fn all_of(d: &Design, sc: &Scenario, counts: fn(&Expectation) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = sc.expects.iter().filter_map(|e| counts(&e.check)).collect();
    // A device that passes something on has to listen as well.
    out.extend(sc.chain.filter(|_| sc.nodes > 1).map(|c| format!("listens {c}")));
    for s in &sc.steps {
        match &s.action {
            Action::Send { part, .. } if d.def(*part).is_virtual() => out.push(format!("listens {part}")),
            Action::Set { part, .. } | Action::Pulse { part, .. } if d.def(*part).class == PartClass::Switch => {
                out.push(finger(*part));
            }
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    out
}

fn finger(part: PartId) -> String {
    format!("finger {part}")
}

/// For a device about which nothing is promised.
fn silent(d: &Design) -> Scenario {
    Scenario {
        name: "nothing".into(),
        duration: 2.0,
        ambient_c: d.limits.ambient_c.mid(),
        nodes: 1,
        chain: None,
        judge: false,
        seldom: None,
        air: Vec::new(),
        steps: Vec::new(),
        cuts: Vec::new(),
        expects: Vec::new(),
        origin: None,
    }
}

/// What of the registry a report reads that is not in the device: which parts there are to repair it with.
pub fn shelf(p: &Project, d: &Design) -> String {
    format!("{:?} {:?}", resistors(p, d), clamps(p))
}

/// Values of the resistors on stock, of the types the device already uses.
fn resistors(p: &Project, d: &Design) -> Vec<f64> {
    let types = d.real_parts().map(|(id, _)| d.def(id)).filter(|def| def.class == PartClass::Resistor);
    let types: BTreeSet<(&str, &str)> = types.map(|def| (def.package.as_str(), def.name.as_str())).collect();
    let mut out = Vec::new();
    for (package, name) in types {
        let Ok(info) = describe(p, package) else { continue };
        let values = info.parts.iter().filter(|x| x.def.name == name).flat_map(|x| &x.values);
        out.extend(values.filter_map(|v| Some(Quantity::parse(v).ok()?.value)));
    }
    out.sort_by(f64::total_cmp);
    out
}

/// Diodes made to take the hardest spark. The one for the least current comes first: little
/// silicon has little capacitance.
fn clamps(p: &Project) -> Vec<Clamp> {
    let mut out = Vec::new();
    for path in p.registry.paths().filter(|path| path.starts_with("diode/")) {
        let Ok(info) = describe(p, path) else { continue };
        for part in &info.parts {
            let product = |(i, circuit): (usize, &Vec<Element>)| {
                let r = &part.variants.get(i).unwrap_or(&part.def).ratings;
                r.esd_contact_volts.filter(|v| *v >= lists::HARDEST_SPARK)?;
                let bv = circuit.iter().find(|e| e.kind == ElementKind::Diode)?.params["bv"];
                let own = || (info.parts.len() > 1).then_some(&part.source);
                let mpn = part.rows.get(i).map(|(_, s)| s).or_else(own).map(|s| s.mpn.clone());
                Some(Clamp { package: path.to_string(), mpn, volts: bv, amps: r.peak_amps? })
            };
            out.extend(part.elements.iter().enumerate().filter_map(product));
        }
    }
    out.sort_by(|a, b| a.amps.total_cmp(&b.amps).then_with(|| (&a.package, &a.mpn).cmp(&(&b.package, &b.mpn))));
    out
}

/// Words the firmware may listen to: what scenarios send, and what looks like a
/// command in the image.
fn commands(d: &Design, all: &[Firmware]) -> Vec<Vec<u8>> {
    const MOST: usize = 8;
    let mut out: Vec<Vec<u8>> = Vec::new();
    let steps = d.scenarios.iter().flat_map(|s| &s.steps);
    for s in steps {
        // What a memory is filled with is no command.
        if let Action::Send { part, bytes } = &s.action
            && d.def(*part).is_virtual()
        {
            out.push(bytes.trim_ascii_end().to_vec());
        }
    }
    let word = |w: &&[u8]| {
        (3..=16).contains(&w.len())
            && w[0].is_ascii_lowercase()
            && w.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_?".contains(c))
    };
    // Without firmware nobody listens.
    if all.is_empty() {
        return Vec::new();
    }
    for f in all {
        out.extend(f.image.split(|b| *b == 0).filter(word).map(<[u8]>::to_vec));
    }
    out.retain(|c| !c.is_empty());
    let mut seen = Vec::new();
    out.retain(|c| {
        !seen.contains(c) && {
            seen.push(c.clone());
            true
        }
    });
    out.truncate(MOST);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const PACKAGE: &str = r#"package "1.0.0"
brief "Of a drive"
part Chopper {
    class harness
    brief "Switches 100000 times a second while it runs"
    pin 1 OUT output drive 100ohm
    pin 2 GND ground
    pin 3 VCC power-in
    stimulus runs 0 0..1 "somebody has pressed start"
    behavior "chopper.c" { symbol chopper }
}
"#;
    const MODEL: &str = r#"#include "nh_model.h"

typedef struct {
    bool high;
} state;

static void wake(nh_part *p, void *at) {
    state *s = at;
    s->high = !s->high && nh_stimulus(p, STIM_RUNS) >= 0.5;
    nh_drive(p, PIN_OUT, s->high ? NH_HIGH : NH_LOW);
    if (nh_stimulus(p, STIM_RUNS) >= 0.5)
        nh_wake_at(p, nh_now(p) + 5 * NH_US);
}

static void power(nh_part *p, void *at, bool on) {
    if (on)
        wake(p, at);
}

static void stimulus(nh_part *p, void *at, int index, double value) {
    (void)index, (void)value;
    wake(p, at);
}

const nh_model chopper = {.name = "chopper", .state_size = sizeof(state), .power = power, .wake = wake, .stimulus = stimulus};
"#;
    const DEVICE: &str = "use passive\nuse world/bench-supply\nuse connector/header\nuse lab/drive\ndevice X {\n net VIN 5V\n net GND ground\n \
         net OUT\n net SOFT\n j: Header4\n j.P1 -- VIN\n j.P2 -- GND\n j.P3 -- OUT\n OUT -- r: Res(1k) -- SOFT\n SOFT -- c: Cap(100nF) -- GND\n \
         harness { b: BenchSupply; b.P -- VIN; b.N -- GND\n m: Chopper; m.VCC -- VIN; m.GND -- GND; m.OUT -- j.P3 }\n}\n\
         scenario runs for 30ms {\n expect volts SOFT ..0.1V to 5ms\n at 5ms set m.runs 1\n expect volts SOFT 2V..3V from 20ms\n}\n";

    /// A motor stands still until somebody presses a button. How long an attack may take is measured
    /// by the device at work, and not by the second in which nothing moves.
    #[test]
    fn as_busy_as_at_work() {
        let mut p = Project::detached();
        let files = [("package.nhl".to_string(), PACKAGE.as_bytes().into()), ("chopper.c".to_string(), MODEL.as_bytes().into())].into();
        p.registry.insert(nihilo_lang::Package { path: "lab/drive".into(), files });
        p.overlay.insert(p.manifest.device.hardware.clone(), DEVICE.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let image = build_with(&p, &d, &[]).unwrap();
        let cancel = AtomicBool::new(false);
        let bench = |nodes, chain| Bench::new(d.clone(), image.clone(), nodes, chain, &cancel);
        let mut w = Watch { progress: &mut |_| {}, cancel: &cancel };
        let surface = Surface::of(&d);
        let feeds = surface.found_by(&d, &d.scenarios[0]).feeds;
        let quiet = Stand::new(bench(1, None), feeds.clone(), Proof::new(&d, &d.scenarios[0], &feeds), Vec::new(), &[]).unwrap();
        let busy = first_look(&d, &surface, &bench, &d.scenarios[0], &mut w).unwrap();
        let (quiet, busy) = (quiet.bench.pace().unwrap(), busy.bench.pace().unwrap());
        assert!(busy > 20.0 * quiet, "{busy:.3e} at work, {quiet:.3e} before");
    }

    #[test]
    fn the_deadly_ones_come_first() {
        let attack = |name: &str, first| Attack::new("esd", name, Cause::Pieces).first(first);
        let all = [attack("a", false), attack("b", true), attack("c", false), attack("d", true)];
        assert_eq!(order(&all), [1, 3, 0, 2]);
    }
}
