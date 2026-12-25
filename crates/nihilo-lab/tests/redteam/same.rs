//! The same attacks give the same report, however they are run.

use crate::devices::{Case, HEALTHY, attack, tell};
use nihilo_ir::{RedteamReport, Verdict};
use nihilo_lab::kept::{Keep, Kept};
use nihilo_lab::{RedteamOptions, Watch, redteam, redteam_kept};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Weak enough that there is something to report.
const WEAK: Case = Case { hardware: HEALTHY, changes: &[("link.P3 -- trx: Smf5v0a -- GND", "")], defines: &["GIVES_UP"] };

/// One or two of every category that has something to say. A device that stays stuck
/// is watched for ten seconds, so only two of these do.
const SOME: [&str; 11] = [
    "power-loss host at rest for 1s",
    "power-loss host while the bus is busy for 1s",
    "power-loss host stops mcu while it reads from 0x44",
    "operator sw held during power-up",
    "operator sw bounces for 20ms",
    "bus BUS_SDA low for 1ms",
    "bus BUS_SDA low for 1s",
    "bus BUS_SCL low for 1s",
    "esd +8kV on link.P3 at rest",
    "miswire link.P3 to VBUS (5V) without supply",
    "tolerance device 7",
];

/// Everything but the time it took.
fn text(mut r: RedteamReport) -> String {
    r.host_seconds = 0.0;
    serde_json::to_string_pretty(&r).unwrap()
}

const BEGIN: &str = "the report begins";

#[test]
#[ignore = "one_processor_or_all starts it in a process of its own"]
fn print_the_report() {
    println!("{BEGIN}\n{}", text(WEAK.attacked(&SOME)));
}

#[test]
fn one_processor_or_all() {
    let all = text(WEAK.attacked(&SOME));
    let me = std::env::current_exe().unwrap();
    let mut alone = Command::new("taskset");
    alone.args(["-c", "0"]).arg(me).args(["--exact", "same::print_the_report", "--ignored", "--nocapture"]);
    let Ok(out) = alone.output() else {
        eprintln!("taskset is not installed: nothing to compare with");
        return;
    };
    let one = String::from_utf8(out.stdout).unwrap();
    let one = one.split_once(BEGIN).unwrap_or_else(|| panic!("{one}")).1;
    assert!(one.trim_start().starts_with(all.as_str()), "the reports differ");
    assert!(all.contains("\"damaged\"") && all.contains("\"stuck\"") && all.contains("\"unharmed\""));
}

#[test]
fn alone_or_among_others() {
    let (p, d) = WEAK.compile();
    let whole = attack(&p, &d, &SOME);
    let mut chosen: Vec<_> = whole.attacks.iter().filter(|a| a.verdict >= Verdict::Stuck).take(3).collect();
    chosen.extend(whole.attacks.iter().filter(|a| a.verdict < Verdict::Stuck).step_by(3).take(2));
    assert!(chosen.len() >= 5);
    for a in chosen {
        let mut r = attack(&p, &d, &[a.name.as_str()]);
        assert!(!r.attacks[0].waves.is_empty(), "{}", a.name);
        r.attacks[0].waves.clear();
        assert_eq!(&r.attacks[0], a, "{}\n{}", tell(&[a]), tell(&[&r.attacks[0]]));
    }
}

/// After an interruption and with a line more in the source nothing is done again, and the
/// findings point to where the parts stand now.
#[test]
fn nobody_waits_for_an_attack_twice() {
    const MOVED: Case =
        Case { changes: &[("link.P3 -- trx: Smf5v0a -- GND", ""), ("device Healthy {", "// A line more.\n\ndevice Healthy {")], ..WEAK };
    let kind = format!("attacks-{}", std::process::id());
    let mut stored = Vec::new();
    let mut on = |case: &Case, only: &[&str]| {
        let (p, d) = case.compile();
        let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
        let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
        let (store, kept) = (Kept::new(&p, &kind), stored.len());
        let keep = Keep::new(&store, String::new());
        let r = redteam_kept(&p, &d, &options, &keep, &mut w).unwrap();
        assert_eq!(keep.taken(), ([0, SOME.len() - 4][kept], only.len()));
        let cache = std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), Into::into).join(&kind);
        let program = std::fs::read_dir(&cache).unwrap().next().unwrap().unwrap().path();
        stored.push(std::fs::read_dir(program).unwrap().count());
        (r, cache)
    };
    let (first, _) = on(&WEAK, &SOME[4..]);
    let (moved, cache) = on(&MOVED, &SOME);
    std::fs::remove_dir_all(cache).unwrap();
    assert_eq!(stored, [SOME.len() - 4, SOME.len()]);
    let places = |r: &RedteamReport| {
        let findings = r.attacks.iter().filter(|a| first.attacks.iter().any(|f| f.name == a.name)).flat_map(|a| a.findings.clone());
        findings.filter_map(|f| f.span).map(|s| s.line).collect::<Vec<_>>()
    };
    assert!(!places(&first).is_empty());
    assert_eq!(places(&moved), places(&first).iter().map(|line| line + 2).collect::<Vec<_>>());
    assert_eq!(text(moved), text(MOVED.attacked(&SOME)));
}

/// Another seed means other random moments, and the same names.
#[test]
fn seeds() {
    let (p, d) = Case::healthy().compile();
    let of = |seed: u64| {
        let options = RedteamOptions { seed, only: vec!["bus noise 1 on bus".into()] };
        let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
        redteam(&p, &d, &options, &mut w).unwrap().attacks.remove(0)
    };
    assert_ne!(of(3).waves, of(4).waves);
}

/// Interrupted in the middle of a run that would take minutes.
#[test]
fn nobody_waits_any_more() {
    let (p, d) = Case::healthy().compile();
    // The compiler has done its work before.
    attack(&p, &d, &["esd +8kV on link.P3 at rest"]);
    let (p, d) = Case { changes: &[("work for 700ms", "work for 3600s")], ..Case::healthy() }.compile();
    let cancel = AtomicBool::new(false);
    std::thread::scope(|s| {
        let run = s.spawn(|| {
            let mut w = Watch { progress: &mut |_| {}, cancel: &cancel };
            let r = redteam(&p, &d, &RedteamOptions::default(), &mut w);
            (Instant::now(), r.unwrap_err().0[0].code.clone())
        });
        std::thread::sleep(Duration::from_secs(2));
        let asked = Instant::now();
        cancel.store(true, Ordering::Relaxed);
        let (over, code) = run.join().unwrap();
        println!("{:?} after it was asked for", over - asked);
        assert_eq!(code, "T011");
        // A second is promised to somebody whose machine does nothing else.
        assert!(over - asked < Duration::from_secs(3));
    });
}
