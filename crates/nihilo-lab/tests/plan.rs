//! The production test of several devices: what it finds, checked by somebody
//! else, and what it does with boards that offer less than it would like.

#[path = "plan/common.rs"]
mod common;
#[path = "plan/electric.rs"]
mod electric;
#[path = "plan/neighbours.rs"]
mod neighbours;
#[path = "plan/referee.rs"]
mod referee;
#[path = "plan/robust.rs"]
mod robust;
#[path = "plan/spice.rs"]
mod spice;

use common::*;
use nihilo_ir::*;
use nihilo_lab::plan::{bench, good, passes, spread};
use nihilo_lab::{Watch, coverage, test_plan};
use nihilo_lang::Project;
use nihilo_native::{Firmware, build_firmware};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// A device with its plan and what that is worth.
struct Tested {
    p: Project,
    d: Design,
    f: Option<Firmware>,
    plan: TestPlan,
    coverage: Coverage,
}

/// Lets an observer follow with `LOUD=1`.
pub fn watched<T>(work: impl FnOnce(&mut Watch) -> Result<T, Diags>) -> Result<T, Diags> {
    let start = Instant::now();
    let loud = std::env::var_os("LOUD").is_some();
    let mut progress = |s: &str| {
        if loud {
            eprintln!("{:7.1} {s}", start.elapsed().as_secs_f64());
        }
    };
    work(&mut Watch { progress: &mut progress, cancel: &AtomicBool::new(false) })
}

/// Works out plan and coverage, or takes those that an earlier run has left in the
/// directory `KEEP`: a campaign goes in parts.
fn tested(name: &str) -> Tested {
    let (p, d) = device(name);
    let l = rows(&d);
    let f = build_firmware(&p, &d).unwrap();
    let kept = std::env::var_os("KEEP").map(|dir| PathBuf::from(dir).join(format!("{name}.json")));
    if let Some(text) = kept.as_ref().and_then(|file| std::fs::read(file).ok()) {
        let (plan, coverage) = serde_json::from_slice(&text).unwrap();
        return Tested { p, d, f, plan, coverage };
    }
    let (start, busy) = (Instant::now(), processor_seconds());
    let plan = watched(|w| test_plan(&p, &d, &l, f.as_ref(), w)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let (planned, busy_with_plan) = (start.elapsed().as_secs_f64(), processor_seconds());
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, f.as_ref(), w)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let t = Tested { p, d, f, plan, coverage };
    let tried = start.elapsed().as_secs_f64() - planned;
    println!("{name}: plan {planned:.1} s, coverage {tried:.1} s, {:.1} faults per second", t.coverage.faults.len() as f64 / tried);
    println!("    processor time {:.1} s and {:.1} s", busy_with_plan - busy, processor_seconds() - busy_with_plan);
    t.show();
    t.contacts();
    t.inrush();
    if let Some(file) = kept {
        std::fs::write(file, serde_json::to_vec(&(&t.plan, &t.coverage)).unwrap()).unwrap();
    }
    t
}

/// Processor time of this program and of the compilers it started, s. 0 where the
/// system does not tell.
fn processor_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let ticks = stat.rsplit(')').next().unwrap_or("").split_whitespace().skip(11).take(4);
    ticks.filter_map(|t| t.parse::<f64>().ok()).sum::<f64>() / 100.0
}

impl Tested {
    fn fault(&self, f: Fault) -> String {
        let part = |p: PartId| &self.d.parts[p].path;
        match f {
            Fault::Missing { part: p } => format!("{} missing", part(p)),
            Fault::Reversed { part: p } => format!("{} reversed", part(p)),
            Fault::Open { pin } => format!("{} open", self.d.pin_path(pin)),
            Fault::Bridge { a, b } => format!("{} - {}", self.d.pin_path(a), self.d.pin_path(b)),
        }
    }
    /// What the plan does not find, except what is none.
    fn escapes(&self) -> Vec<String> {
        let c = &self.coverage;
        let all = c.faults.iter().enumerate().filter(|(i, f)| f.1.is_none() && !c.harmless.contains(i));
        all.map(|(_, f)| self.fault(f.0)).collect()
    }
    fn show(&self) {
        let c = &self.coverage;
        println!("{:.0} s for the operator, {:.1} % of {} faults", self.plan.seconds, 100.0 * c.share(), c.faults.len());
        for (i, s) in self.plan.steps.iter().enumerate() {
            let found = c.faults.iter().filter(|f| f.1 == Some(i)).count();
            println!("{i:3} finds {found:3}  {} : {}", s.name, serde_json::to_string(&s.action).unwrap());
        }
        for n in &self.plan.notes {
            println!("    {} {}", n.code, n.message);
        }
        for ((fault, step), why) in c.faults.iter().zip(&c.reasons) {
            println!("    {:42} {:>3} {why}", self.fault(*fault), step.map_or("-".into(), |s| s.to_string()));
        }
    }

    /// Every net that a step touches has a contact, no contact is idle, and all of them
    /// fit into one jig.
    fn contacts(&self) {
        let serial = self.plan.serial.as_ref();
        let touched = |s: &TestStep| match s.action {
            TestAction::MeasureOhms { from, to, .. } => vec![from, to],
            TestAction::MeasureFarads { net, .. } | TestAction::Power { net, .. } => vec![net],
            TestAction::MeasureVolts { net, .. } | TestAction::Flash { net, .. } => vec![net],
            TestAction::Send { .. } => vec![serial.expect("somebody listens").rx],
            TestAction::Expect { .. } => vec![serial.expect("somebody speaks").tx],
            TestAction::MeasureSupplyAmps { .. } | TestAction::Operator { .. } => vec![],
        };
        let mut used: Vec<NetId> = self.plan.steps.iter().flat_map(touched).chain([self.d.ground]).collect();
        used.sort();
        used.dedup();
        let mut there: Vec<NetId> = self.plan.probes.iter().map(|p| p.net).collect();
        there.sort();
        assert_eq!(there, used, "nets with a contact, and nets that need one");
        for (i, a) in self.plan.probes.iter().enumerate() {
            for b in self.plan.probes[i + 1..].iter().filter(|b| b.from_below == a.from_below) {
                let gap = (a.at_mm.0 - b.at_mm.0).hypot(a.at_mm.1 - b.at_mm.1);
                assert!(gap >= 2.4, "{} and {} are {gap:.2} mm apart", a.name, b.name);
            }
        }
    }

    /// How long the supplies work at their limit until a good board has its voltages.
    fn inrush(&self) {
        let stand = bench::Stand::new(&self.p, &self.d, self.plan.serial, self.f.as_ref()).unwrap();
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        let mut from = 0.0;
        for step in &self.plan.steps {
            b.step(&step.action);
            // Power starts on a fresh board.
            if let TestAction::Power { volts, limit_amps, .. } = step.action {
                let watts = volts * limit_amps;
                println!("    {}: {:.0} ms at {limit_amps} A, a bad board gets {watts:.2} W at most", step.name, (b.now() - from) * 1e3);
                from = b.now();
            }
        }
        println!("    a good board takes {:.1} mA at most, averaged over a step", b.most_amps * 1e3);
    }

    /// Asks the referee about some of the faults, and about the good board.
    fn second_opinion(&self, sample: usize) {
        let mut random = Random(17);
        let count = self.coverage.faults.len();
        let mut picks: Vec<usize> = (0..count).collect();
        if sample < count {
            picks = (0..sample).map(|_| (random.next() * count as f64) as usize).collect();
            picks.sort();
            picks.dedup();
        }
        let faults: Vec<Option<usize>> = std::iter::once(None).chain(picks.into_iter().map(Some)).collect();
        let judged = watched(|w| {
            let one =
                |i: &Option<usize>| referee::judge(&self.p, &self.d, &self.plan, self.f.as_ref(), i.map(|i| self.coverage.faults[i].0));
            w.each(&faults, one, |_, _| None)
        });
        let mut wrong = Vec::new();
        for (i, step) in faults.iter().zip(judged.unwrap()) {
            let Some(i) = i else {
                assert_eq!(step, None, "the good board, written as text, fails");
                continue;
            };
            let (fault, own) = self.coverage.faults[*i];
            if own.is_some() != step.is_some() {
                wrong.push(format!("{}: step {own:?} by the report, {step:?} by the referee", self.fault(fault)));
            }
        }
        assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), faults.len() - 1, wrong.join("\n"));
        println!("the referee agrees on {} faults", faults.len() - 1);
    }

    /// Good boards of all kinds on good jigs pass.
    fn no_false_alarms(&self, boards: usize) {
        let stand = bench::Stand::new(&self.p, &self.d, self.plan.serial, self.f.as_ref()).unwrap();
        let factors = spread::factors(&self.d);
        let steps: Vec<TestAction> = self.plan.steps.iter().map(|s| s.action.clone()).collect();
        let jobs: Vec<u64> = (1..=boards as u64).collect();
        let one = |seed: &u64| {
            let mut random = Random(*seed);
            let at: Vec<f64> = factors.iter().map(|_| random.next()).collect();
            good::run(&stand, &factors, &steps, |f| at[f]).unwrap()
        };
        let mut wrong = Vec::new();
        for (seed, readings) in jobs.iter().zip(watched(|w| w.each(&jobs, one, |_, _| None)).unwrap()) {
            for (step, r) in self.plan.steps.iter().zip(readings) {
                if !passes(&step.action, &r) {
                    wrong.push(format!("board {seed} at `{}`: {}", step.name, r.show(&step.action)));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        println!("{boards} good boards pass");
    }
}

/// Numbers from 0 to 1 (splitmix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn a_light_without_a_chip() {
    let t = tested("lamp");
    // The jig touches the board and not the plug.
    assert_eq!(t.escapes(), ["plug.P2 open"]);
    t.second_opinion(usize::MAX);
    t.no_false_alarms(20);
}

#[test]
fn two_supplies() {
    let t = tested("valve");
    t.second_opinion(usize::MAX);
    t.no_false_alarms(20);
}

#[test]
fn parts_on_both_sides() {
    let t = tested("node");
    let filter = ["mcu.c_pd7 missing", "mcu.PD7 open", "mcu.c_pd7.A open", "mcu.c_pd7.B open"];
    // The firmware listens to nobody, and the jig touches the board and not the plug.
    let unheard = ["mcu.PD6 open", "plug.P1 open", "plug.P2 open"];
    let spare = ["mcu.PD7 - mcu.PA1", "mcu.PA2 - mcu.VSS", "mcu.VSS - mcu.PD0", "mcu.PD0 - mcu.VDD", "mcu.PC2 - mcu.PC3"];
    // The light is on as it should be, and 43 mA flow only while the firmware starts.
    let hidden = ["env.SCL - rled.B", "mcu.VDD - mcu.PC0"];
    let mut known = [&filter[..], &unheard, &spare, &hidden].concat();
    known.sort();
    let mut escapes = t.escapes();
    escapes.sort();
    assert_eq!(escapes, known);
    t.second_opinion(30);
    t.no_false_alarms(20);
}

#[test]
fn a_chip_that_says_nothing() {
    let t = tested("blink");
    t.second_opinion(20);
    t.no_false_alarms(20);
}

/// The example, as a campaign: `KEEP=<directory> cargo test --release -- --ignored
/// sentinel --test-threads=1`.
#[test]
#[ignore = "takes a minute"]
fn sentinel_plan() {
    tested("sentinel");
}

#[test]
#[ignore = "takes a minute"]
fn sentinel_referee() {
    tested("sentinel").second_opinion(24);
}

#[test]
#[ignore = "takes minutes"]
fn sentinels_two_hundred() {
    tested("sentinel").no_false_alarms(200);
}
