//! The production test of several devices: what it finds, checked by somebody
//! else, and what it does with boards that offer less than it would like.

#[path = "plan/chance.rs"]
mod chance;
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

use chance::Random;
use common::*;
use nihilo_ir::*;
use nihilo_lab::plan::{agrees, bench, passes};
use nihilo_lab::{Watch, Work, coverage, sheet, starts, test_plan};
use nihilo_lang::Project;
use nihilo_native::{Firmware, build_firmware};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// A device with its plan and what that is worth.
struct Tested {
    p: Project,
    d: Design,
    f: Vec<Firmware>,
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
/// directory `KEEP`: a campaign goes in parts. `name-sheet.json` there is what the
/// operator's script gets.
fn tested(name: &str) -> Tested {
    let (p, d) = device(name);
    let l = rows(&d);
    let f = build_firmware(&p, &d).unwrap();
    let keep = std::env::var_os("KEEP").map(PathBuf::from);
    let kept = keep.as_ref().map(|dir| dir.join(format!("{name}.json")));
    if let Some(text) = kept.as_ref().and_then(|file| std::fs::read(file).ok()) {
        let (plan, coverage) = serde_json::from_slice(&text).unwrap();
        return Tested { p, d, f, plan, coverage };
    }
    let (start, busy) = (Instant::now(), processor_seconds());
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    println!("{name}: plan {:.1} s, processor time {:.1} s", start.elapsed().as_secs_f64(), processor_seconds() - busy);
    let mut t = Tested { p, d, f, plan, coverage: Coverage::default() };
    t.contacts();
    t.inrush();
    t.nobody_hurries();
    t.at_any_pace();
    t.beside_the_adapter();
    let (start, busy) = (Instant::now(), processor_seconds());
    t.coverage = watched(|w| coverage(&t.p, &t.d, &l, &t.plan, &t.f, w)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let (tried, faults) = (start.elapsed().as_secs_f64(), t.coverage.faults.len() as f64);
    println!("    coverage {tried:.1} s, processor time {:.1} s, {:.1} faults per second", processor_seconds() - busy, faults / tried);
    t.show();
    if let Some(dir) = keep {
        let sheet = sheet(&t.d, &l, &t.plan, &t.coverage);
        std::fs::write(dir.join(format!("{name}.json")), serde_json::to_vec(&(&t.plan, &t.coverage)).unwrap()).unwrap();
        std::fs::write(dir.join(format!("{name}-sheet.json")), serde_json::to_string_pretty(&sheet).unwrap() + "\n").unwrap();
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
    /// The plan finds everything but `known`, and what is no fault at all.
    fn only_these_escape(&self, known: &[&[&str]]) {
        let c = &self.coverage;
        let all = c.faults.iter().enumerate().filter(|(i, f)| f.1.is_none() && !c.harmless.contains(i));
        let mut escapes: Vec<String> = all.map(|(_, f)| self.fault(f.0)).collect();
        let mut known = known.concat();
        escapes.sort();
        known.sort();
        assert_eq!(escapes, known);
    }
    /// What the operator is asked, word for word.
    fn asks(&self, wanted: &[&str]) {
        let prompt = |s: &TestStep| if let TestAction::Operator { prompt, .. } = &s.action { Some(prompt.clone()) } else { None };
        assert_eq!(self.plan.steps.iter().filter_map(prompt).collect::<Vec<_>>(), wanted);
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
    /// fit into one jig. The serial adapter was on both of its lines in every simulation, so
    /// it is on the jig, too.
    fn contacts(&self) {
        let serial = self.plan.serial.as_ref();
        let adapter = serial.iter().flat_map(|s| [Some(s.tx), s.rx]).flatten();
        let touched = |s: &TestStep| match s.action {
            TestAction::MeasureOhms { from, to, .. } => vec![from, to],
            TestAction::MeasureFarads { net, .. } | TestAction::MeasureDrop { net, .. } | TestAction::Power { net, .. } => vec![net],
            TestAction::MeasureVolts { net, .. } => vec![net],
            TestAction::Flash { net, clock, .. } => std::iter::once(net).chain(clock).collect(),
            TestAction::Send { .. } | TestAction::Expect { .. } if self.plan.usb.is_some() => vec![],
            TestAction::Send { .. } => vec![serial.expect("there is a line").rx.expect("the board listens")],
            TestAction::Expect { .. } => vec![serial.expect("somebody speaks").tx],
            TestAction::MeasurePlugs { .. } | TestAction::MeasureSupplyAmps { .. } | TestAction::Operator { .. } => vec![],
        };
        let mut used: Vec<NetId> = self.plan.steps.iter().flat_map(touched).chain([self.d.ground]).chain(adapter).collect();
        used.sort();
        used.dedup();
        let in_plugs: Vec<NetId> = self.plan.plugs.iter().flat_map(|plug| &plug.wires).map(|w| w.1).collect();
        used.retain(|net| !in_plugs.contains(net));
        for (part, (pin, net)) in self.plan.plugs.iter().flat_map(|plug| plug.wires.iter().map(|w| (plug.part, *w))) {
            assert_eq!(self.d.parts[part].pins[pin], Some(net), "{} {pin}", self.d.parts[part].path);
        }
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

    /// How long the supplies work at their limit until a good board has its voltages, and
    /// that the limit is no larger than this plan needs.
    fn inrush(&self) {
        let stand = bench::Stand::new(&self.p, &self.d, &self.plan, &self.f).unwrap();
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        let mut from = 0.0;
        for step in &self.plan.steps {
            b.step(&step.action);
            if let TestAction::Operator { .. } = step.action {
                b.idle(3.0);
            }
            // Power starts on a fresh board.
            if let TestAction::Power { volts, limit_amps, .. } = step.action {
                let watts = volts * limit_amps;
                println!("    {}: {:.0} ms at {limit_amps} A, a bad board gets {watts:.2} W at most", step.name, (b.now() - from) * 1e3);
                from = b.now();
            }
        }
        println!("    a good board takes {:.1} mA at most, averaged over half a second", b.most_amps * 1e3);
        for step in &self.plan.steps {
            if let TestAction::Power { limit_amps, .. } = step.action {
                // Twice what it takes, on the next mark of 1, 2, 5, 10.
                let fits = 2.0 * b.most_amps..=(5.0 * b.most_amps).max(0.05);
                assert!(fits.contains(&limit_amps), "{}: {limit_amps} A for a board that takes {} A", step.name, b.most_amps);
            }
        }
    }

    /// Who does not find a buzzer silent hears a tone.
    fn nobody_hears_direct_current(&self) {
        for ((fault, step), why) in self.coverage.faults.iter().zip(&self.coverage.reasons) {
            let Some(step) = step.map(|s| &self.plan.steps[s]) else { continue };
            if matches!(&step.action, TestAction::Operator { prompt, .. } if prompt.contains(" silent?")) {
                assert!(why.ends_with("Hz"), "{} at `{}`: {why}", self.fault(*fault), step.name);
            }
        }
    }

    /// What somebody sees on a good board stays true until he does something else, the
    /// supply bears it for as long, and he can do what he is told.
    fn nobody_hurries(&self) {
        let stand = bench::Stand::new(&self.p, &self.d, &self.plan, &self.f).unwrap();
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        for step in &self.plan.steps {
            let r = b.step(&step.action);
            assert!(passes(&step.action, &r), "`{}`: {}", step.name, r.show(&step.action));
            let TestAction::Operator { prompt, acts, sees, .. } = &step.action else { continue };
            let held = acts.iter().any(|(_, a)| matches!(a, Action::Pulse { hold, .. } if *hold >= 1.0));
            assert_eq!(prompt.starts_with("Hold "), held, "{prompt}");
            let mut sees = sees.clone();
            for e in &mut sees {
                match e {
                    Expectation::Amps { part, from, to, .. } => {
                        let light = self.d.def(*part).class == PartClass::Led;
                        assert!(!light || *to - *from >= 1.0, "nobody looks for only {} s: {prompt}", *to - *from);
                        (*from, *to) = (3.0, 5.0);
                    }
                    Expectation::Frequency { from, to, .. } => (*from, *to) = (3.0, 5.0),
                    Expectation::Lit { by, .. } => *by = Some(5.0),
                    other => panic!("nobody sees {other:?}"),
                }
            }
            if held || sees.is_empty() {
                continue;
            }
            let (prompt, prompt_zh) = (format!("{prompt} (some seconds later)"), String::new());
            let later = TestAction::Operator { prompt, prompt_zh, acts: vec![], sees, fitted: vec![], seconds: 0.0 };
            let r = b.step(&later);
            assert!(passes(&later, &r), "`{}`, some seconds later: {}", step.name, r.show(&later));
        }
    }

    /// However long somebody takes from one step to the next, a good board passes.
    fn at_any_pace(&self) {
        let stand = bench::Stand::new(&self.p, &self.d, &self.plan, &self.f).unwrap();
        for pause in [0.3, 1.1, 2.9, 4.0, 6.5] {
            let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
            for step in &self.plan.steps {
                let r = b.step(&step.action);
                assert!(passes(&step.action, &r), "`{}`, {pause} s after the step before: {}", step.name, r.show(&step.action));
                if !referee::still(&step.action) {
                    b.idle(pause);
                }
            }
        }
    }

    /// The script holds TX of the serial adapter low while the board has no power, and
    /// nobody knows what is behind its RX. No meter looks at a line with something on it.
    fn beside_the_adapter(&self) {
        let Some(port) = self.plan.serial else { return };
        for s in &self.plan.steps {
            if let TestAction::MeasureOhms { from: net, .. } | TestAction::MeasureFarads { net, .. } = s.action {
                assert!(net != port.tx && Some(net) != port.rx, "`{}` reads the adapter", s.name);
            }
        }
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
            let one = |i: &Option<usize>| referee::judge(&self.p, &self.d, &self.plan, &self.f, i.map(|i| self.coverage.faults[i].0));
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
        let stand = bench::Stand::new(&self.p, &self.d, &self.plan, &self.f).unwrap();
        let still = |s: &&TestStep| referee::still(&s.action);
        let (still, live) = self.plan.steps.split_at(self.plan.steps.iter().take_while(still).count());
        let jobs: Vec<u64> = (1..=boards as u64).collect();
        let one = |seed: &u64| {
            let run = |steps: &[TestStep], asleep: bool| {
                let (board, room) = chance::board(&stand.design, *seed, asleep);
                let mut b = bench::Bench::new(&stand, &board, room).unwrap();
                steps.iter().map(|s| b.step(&s.action)).collect::<Vec<_>>()
            };
            let (board, room) = chance::board(&stand.design, *seed, false);
            let around = chance::measured(&self.plan, &self.d, &board, &room, *seed);
            ([run(still, true), run(live, false)].concat(), around)
        };
        let mut wrong = Vec::new();
        for (seed, (readings, around)) in jobs.iter().zip(watched(|w| w.each(&jobs, one, |_, _| None)).unwrap()) {
            for (i, (step, r)) in self.plan.steps.iter().zip(readings).enumerate() {
                if !passes(&step.action, &r) || !agrees(&self.plan, i, &r, &around) {
                    wrong.push(format!("board {seed} at `{}`: {}", step.name, r.show(&step.action)));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        println!("{boards} good boards pass");
    }

    /// Whoever measures what is around the board finds a sensor that is as far off as solder
    /// flux makes it, wherever in the range of the test he works. By itself such a board
    /// passes, or it would not take a thermometer.
    fn sensors_tell_the_truth(&self, wanted: &[(&str, f64)]) {
        let asked: Vec<&str> = self.plan.around.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(asked, wanted.iter().map(|w| w.0).collect::<Vec<_>>());
        let stand = bench::Stand::new(&self.p, &self.d, &self.plan, &self.f).unwrap();
        // What a board says while it is `off` by so much, and what somebody measures there.
        let judge = |at: &[f64], off: &[f64]| {
            let (mut board, mut room) = (stand.design.clone(), bench::Room::USUAL);
            for ((a, at), off) in self.plan.around.iter().zip(at).zip(off) {
                if a.unit == Unit::Celsius {
                    room.celsius = at + off;
                    continue;
                }
                let own = board.defs.iter_mut().flat_map(|def| &mut def.stimuli).filter(|s| s.name == a.name);
                own.for_each(|s| s.default.value = at + off);
            }
            let mut b = bench::Bench::new(&stand, &board, room).unwrap();
            let steps = self.plan.steps.iter().enumerate();
            steps.map(|(i, s)| (b.step(&s.action), i)).filter(|(r, i)| !agrees(&self.plan, *i, r, at)).count()
        };
        let none = vec![0.0; wanted.len()];
        for share in [0.3, 0.5, 0.7] {
            let at: Vec<f64> = self.plan.around.iter().map(|a| a.range.min + (a.range.max - a.range.min) * share).collect();
            assert_eq!(judge(&at, &none), 0, "a good board at {at:?}");
            for (k, (name, far)) in wanted.iter().enumerate() {
                for off in [-far, *far] {
                    let mut wrong = none.clone();
                    wrong[k] = off;
                    assert!(judge(&at, &wrong) > 0, "at {at:?} nobody notices that `{name}` is {off} off");
                }
            }
        }
    }
}

#[test]
fn a_light_without_a_chip() {
    let t = tested("lamp");
    // The light goes out with the finger.
    t.asks(&["Put the plug of the jig into connector J1: does it go in?", "Hold button SW1 down. Is red light D1 lit?"]);
    // The plug feels its contacts.
    t.only_these_escape(&[]);
    t.second_opinion(usize::MAX);
    t.no_false_alarms(20);
}

/// A draft says what the test of a board finds, or that it is long work. Which of both it says follows from the board: not from how quick
/// this computer is, what else it has to do or whether it has seen this board before.
#[test]
fn no_clock_decides_what_is_long() {
    for name in ["lamp", "sentinel"] {
        let (p, d) = device(name);
        let (l, f) = (rows(&d), build_firmware(&p, &d).unwrap());
        let work = || watched(|w| starts(&p, &d, &l, &f, w)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let first = work();
        assert!(first.labour > 0.0, "{name}: {first:?}");
        for seconds in [0.0, first.seconds * 10.0, 1e5] {
            assert_eq!(Work { seconds, ..first }.is_long(), first.is_long(), "{name}: {first:?} with {seconds} s");
        }
        assert_eq!(Work { seconds: first.seconds, ..work() }, first, "{name}");
        assert!(Work { labour: 1e4, ..first }.is_long() && !Work { labour: 1.0, ..first }.is_long());
    }
}

/// 1880 uF at 5 V: 19 mA averaged over half a second, and with twice that, or the 50 mA below which no supply is set, they need
/// 190 ms, of which the jig waits 100. A limit from the average alone turns every good board down.
#[test]
fn a_store_that_fills_at_once() {
    let (p, d) = device("store");
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, &[], w)).unwrap_or_else(|e| panic!("{e:?}"));
    let stand = bench::Stand::new(&p, &d, &plan, &[]).unwrap();
    let start = |share: f64| {
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        let mut power = plan.steps.iter().filter_map(|s| match s.action.clone() {
            TestAction::Power { net, volts, limit_amps } => Some(TestAction::Power { net, volts, limit_amps: limit_amps * share }),
            _ => None,
        });
        b.step(&power.next().expect("this board gets power"))
    };
    // As much to spare as for what a board takes all the time, and no more than a mark above that.
    assert_eq!(start(0.5), bench::Reading::Done);
    assert_ne!(start(0.15), bench::Reading::Done);
}

/// Nobody can tell a board anything that has no serial port on its USB, and the script says so at that step.
#[test]
fn a_port_that_does_not_appear() {
    let t = tested("socket");
    let socket = t.d.part_by_path("usb.j").unwrap();
    let told = |d: &Design| {
        let stand = bench::Stand::new(&t.p, d, &t.plan, &t.f).unwrap();
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        for step in t.plan.steps.iter().filter(|s| matches!(s.action, TestAction::Power { .. } | TestAction::Flash { .. })) {
            assert_eq!(b.step(&step.action), bench::Reading::Done, "{}", step.name);
        }
        b.step(&TestAction::Send { text: "test".into(), after_seconds: 0.0, then: Vec::new() })
    };
    assert_eq!(told(&t.d), bench::Reading::Done);
    let mut deaf = t.d.clone();
    for name in ["DP1", "DP2"] {
        let pin = t.d.def(socket).pin(name).unwrap();
        if let Some(net) = deaf.parts[socket].pins[pin].take() {
            deaf.nets[net].pins.retain(|r| *r != PinRef { part: socket, pin });
        }
    }
    assert_eq!(told(&deaf), bench::Reading::Refused("no serial port of the board has appeared".into()));
}

/// What is not in the jig costs nothing there: a power brick has a converter of its own, and it is not on the board.
#[test]
fn a_brick_that_stays_at_home() {
    let work = |supply: &str| {
        let text = format!(
            "use passive\nuse connector/header\nuse world/adapter\nuse world/bench-supply\ndevice D {{\n net V12 12V\n net GND ground\n j: Header4\n \
             j.P1 -- V12\n j.P2 -- GND\n V12 -- c: Cap(10uF, volts: 25V) -- GND\n harness {{\n a: {supply}\n a.P -- j.P1\n a.N -- j.P2\n }}\n}}\n"
        );
        let mut p = Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), text);
        let compiled = nihilo_lang::compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let stand = bench::Stand::new(&p, &d, None, &[]).unwrap();
        let mut b = bench::Bench::new(&stand, &stand.design, bench::Room::USUAL).unwrap();
        b.idle(0.2);
        b.pace().unwrap()
    };
    let (ideal, brick) = (work("BenchSupply"), work("Adapter(12V, 2A)"));
    assert!(brick <= 1.1 * ideal, "{brick} steps a second with a brick, {ideal} with an ideal supply");
}

#[test]
fn two_supplies() {
    let t = tested("valve");
    t.asks(&["Put the plug of the jig into connector J1: does it go in?", "Hold button SW1 down. Are green lights D1 and D2 lit?"]);
    t.only_these_escape(&[]);
    t.second_opinion(usize::MAX);
    t.no_false_alarms(20);
}

#[test]
fn parts_on_both_sides() {
    let t = tested("node");
    t.asks(&["Put the plug of the jig into connector J1: does it go in?", "Does green light D1 flash?"]);
    let filter = ["mcu.c_pd7 missing", "mcu.PD7 open", "mcu.c_pd7.A open", "mcu.c_pd7.B open"];
    // The firmware listens to nobody, and no step measures from one unused contact of a plug to the next.
    let unheard = ["mcu.PD6 open", "plug.P3 - plug.P4"];
    let spare = ["mcu.PD7 - mcu.PA1", "mcu.PA2 - mcu.VSS", "mcu.VSS - mcu.PD0", "mcu.PD0 - mcu.VDD", "mcu.PC2 - mcu.PC3"];
    // The light is on as it should be.
    let hidden = ["env.SCL - rled.B"];
    // A free pin on the line on which it speaks, and the capacitor of the reset on the one on
    // which nobody listens. Only leakage would tell, and the adapter is on both lines.
    let beside_the_adapter = ["mcu.PD4 - mcu.PD5", "mcu.PD6 - mcu.PD7"];
    t.only_these_escape(&[&filter, &unheard, &spare, &hidden, &beside_the_adapter]);
    t.second_opinion(30);
    t.no_false_alarms(20);
    t.sensors_tell_the_truth(&[("temperature", 5.0)]);
}

#[test]
fn a_chip_that_says_nothing() {
    let t = tested("blink");
    // The button switches the light over.
    t.asks(&["Put the plug of the jig into connector J1: does it go in?", "Press button SW1 once, briefly. Is green light D1 lit?"]);
    // The supply behind the damping resistor is fed through that.
    let fed = |s: &TestStep| if let TestAction::Power { net, .. } = s.action { Some(t.d.nets[net].name.clone()) } else { None };
    assert_eq!(t.plan.steps.iter().filter_map(fed).collect::<Vec<_>>(), ["VBUS"]);
    // Filters: at the reset, 100 nF beside 10 uF, and 1 uF beside 10 uF.
    let filter = ["mcu.c_pd7 missing", "mcu.PD7 open", "mcu.c_pd7.A open", "mcu.c_pd7.B open"];
    let small = ["mcu.c_vdd missing", "mcu.c_vdd.A open", "mcu.c_vdd.B open", "usb.cin missing", "usb.cin.A open", "usb.cin.B open"];
    // Lines for data, which this device leaves free and a computer does not. The plug holds them together.
    let data = ["usb.j.DP1 - usb.j.DN2", "usb.j.DP1 - usb.j.DN1", "usb.j.DN1 - usb.j.DP2", "usb.j.DP2 - usb.j.SBU1"];
    // It only works while a surge comes in.
    let surge = ["usb.tvs missing", "usb.tvs.A open", "usb.tvs.K open"];
    let spare =
        ["mcu.PD6 - mcu.PD7", "mcu.PD7 - mcu.PA1", "mcu.PA2 - mcu.VSS", "mcu.VSS - mcu.PD0", "mcu.PD0 - mcu.VDD", "mcu.PC1 - mcu.PC2"];
    t.only_these_escape(&[&filter, &small, &data, &surge, &spare]);
    // What a contact more, or a meter between two wires of the plug, would find is not hidden from all.
    let c = &t.coverage;
    let unseen: Vec<String> = c.unseen.iter().map(|i| t.fault(c.faults[*i].0)).collect();
    for hidden in small.iter().chain(&surge).chain(&["mcu.VSS - mcu.PD0"]) {
        assert!(unseen.iter().any(|f| f == hidden), "{hidden}: {unseen:?}");
    }
    assert!(!unseen.iter().any(|f| filter.contains(&f.as_str()) || data.contains(&f.as_str())), "{unseen:?}");
    assert!(c.unseen.iter().all(|i| c.faults[*i].1.is_none()));
    t.second_opinion(20);
    t.no_false_alarms(20);
}

#[test]
fn what_depends_on_the_moment() {
    let t = tested("patient");
    t.asks(&["Put the plug of the jig into connector J1: does it go in?", "Press button SW1 once, briefly."]);
    let says = |s: &TestStep| match &s.action {
        TestAction::Expect { text, numbers, .. } => Some((text.clone(), numbers.clone())),
        _ => None,
    };
    // The first press is the first, whoever comes when.
    let any = vec![Range::new(f64::NEG_INFINITY, f64::INFINITY)];
    let wanted = [("patient 1.0.0", vec![]), ("up {} s", any.clone()), ("press 1 at {} s", any)];
    assert_eq!(t.plan.steps.iter().filter_map(says).collect::<Vec<_>>(), wanted.map(|(text, numbers)| (text.to_string(), numbers)));
    t.second_opinion(20);
    t.no_false_alarms(20);
}

/// A chip with SWDIO and SWCLK: the jig has a contact on each, and what is wrong with either is
/// found when the firmware is written.
#[test]
fn written_over_two_wires() {
    let t = tested("arm");
    let pin = |name: &str| t.d.net_of(t.d.mcus().next().unwrap(), name).unwrap();
    let writes = |s: &TestStep| if let TestAction::Flash { net, clock, .. } = s.action { Some((net, clock)) } else { None };
    let at = t.plan.steps.iter().position(|s| writes(s).is_some()).unwrap();
    assert_eq!(writes(&t.plan.steps[at]), Some((pin("PA13"), Some(pin("PA14")))));
    let found = |what: &str| t.coverage.faults.iter().find(|f| t.fault(f.0) == what).unwrap_or_else(|| panic!("no fault {what}")).1;
    for fault in ["mcu.PA13 open", "mcu.PA14 open"] {
        assert_eq!(found(fault), Some(at), "{fault}");
    }
    assert!(found("mcu.PA13 - mcu.PA14").is_some_and(|step| step <= at));
    t.second_opinion(20);
}

/// Every resistor is off by as much as it may be, to the side that makes the voltage
/// higher. The board is good, so what it says is no reason to throw it away.
#[test]
fn all_tolerances_to_one_side() {
    let t = tested("gauge");
    let stand = bench::Stand::new(&t.p, &t.d, &t.plan, &t.f).unwrap();
    let mut board = stand.design.clone();
    for (names, share) in [(["r2", "r3", "r4", "r5"], 0.99), (["r1", "r6", "r7", "r8"], 1.01)] {
        for name in names {
            *board.parts[t.d.part_by_path(name).unwrap()].elements[0].params.get_mut("ohms").unwrap() *= share;
        }
    }
    let mut b = bench::Bench::new(&stand, &board, bench::Room::USUAL).unwrap();
    for step in &t.plan.steps {
        let r = b.step(&step.action);
        assert!(passes(&step.action, &r), "`{}`: {}", step.name, r.show(&step.action));
    }
    let left_out = |n: &Diag| n.code == "Q005" && n.message.contains("`says `half ..``") && n.message.contains("too much");
    assert!(t.plan.notes.iter().any(left_out), "{:?}", t.plan.notes);
}

#[test]
#[ignore = "takes a minute"]
fn sentinel_tells_the_truth() {
    let t = tested("sentinel");
    t.sensors_tell_the_truth(&[("temperature", 5.0), ("humidity", 0.2)]);
}

/// The example, as a campaign: `KEEP=<directory> cargo test --release -- --ignored
/// sentinel --test-threads=1`.
#[test]
#[ignore = "takes a minute"]
fn sentinel_plan() {
    tested("sentinel").nobody_hears_direct_current();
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

/// The only port of the device is the one its chip has over USB. A computer lies beside the jig and the
/// cable goes into the socket: that is an adapter, too.
#[test]
fn the_port_that_the_board_has_itself() {
    let t = tested("socket");
    let usb = t.plan.usb.as_ref().expect("a cable in the socket");
    let socket = t.d.part_by_path("usb.j").unwrap();
    assert_eq!((&usb.plug, t.d.parts[usb.computer].path.as_str(), t.plan.serial), (&t.d.parts[socket].refdes, "pc", None));
    let talk = |s: &TestStep| match &s.action {
        TestAction::Expect { text, .. } => Some(format!("< {text}")),
        TestAction::Send { text, .. } => Some(format!("> {text}")),
        _ => None,
    };
    assert_eq!(t.plan.steps.iter().filter_map(talk).collect::<Vec<_>>(), ["< socket 1.0", "> test"]);
    t.asks(&["Is green light D1 lit?"]);
    let notes = |code: &str| t.plan.notes.iter().filter(|n| n.code == code).map(|n| n.message.clone()).collect::<Vec<_>>();
    assert_eq!([notes("Q003"), notes("Q011")], [Vec::<String>::new(), vec![]]);
    // Some computers take longer to open the port.
    assert!(notes("Q005").iter().any(|n| n.contains("half way") && n.contains("finds the port")), "{:?}", notes("Q005"));
    let found = |what: &str| t.coverage.faults.iter().find(|f| t.fault(f.0) == what).unwrap_or_else(|| panic!("no fault {what}")).1;
    for fault in ["rdp missing", "rdm.A open", "esd missing", "usb.j.DP1 open", "usb.j.DN1 open"] {
        assert!(found(fault).is_some(), "{fault}");
    }
    // The cable goes in one way round.
    assert_eq!([found("usb.j.DP2 open"), found("usb.j.DN2 open")], [None, None]);
    t.no_false_alarms(8);
}
