//! Devices for the tests of the attacks: files of this directory with one thing
//! changed.
// Each test uses a part of this.
#![allow(dead_code)]

use nihilo_ir::{AttackResult, Design, RedteamReport, Severity};
use nihilo_lab::{RedteamOptions, Watch, redteam};
use nihilo_lang::{Project, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub const HEALTHY: &str = include_str!("healthy.nhl");
pub const LAMP: &str = include_str!("lamp.nhl");
const FIRMWARE: &str = include_str!("patient.c");

/// `hardware` with every `from` replaced, and the firmware with macros set.
pub struct Case {
    pub hardware: &'static str,
    pub changes: &'static [(&'static str, &'static str)],
    pub defines: &'static [&'static str],
}

impl Case {
    pub fn healthy() -> Case {
        Case { hardware: HEALTHY, changes: &[], defines: &[] }
    }

    pub fn compile(&self) -> (Project, Design) {
        let mut text = self.hardware.to_string();
        for (from, to) in self.changes {
            assert_eq!(text.matches(from).count(), 1, "`{from}`");
            text = text.replace(from, to);
        }
        let mut p = Project::detached();
        p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("redteam");
        p.manifest.device.name = "patient".into();
        if text.contains("mcu/") {
            p.manifest.device.firmware = vec!["fw/main.c".into()];
            p.manifest.device.defines = self.defines.iter().map(|d| (d.to_string(), "1".to_string())).collect();
            p.overlay.insert("fw/main.c".into(), FIRMWARE.into());
        }
        p.overlay.insert(p.manifest.device.hardware.clone(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        (p, d)
    }

    pub fn attacked(&self, only: &[&str]) -> RedteamReport {
        let (p, d) = self.compile();
        attack(&p, &d, only)
    }
}

pub fn attack(p: &Project, d: &Design, only: &[&str]) -> RedteamReport {
    let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
    let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
    redteam(p, d, &options, &mut w).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())))
}

pub fn bad(r: &RedteamReport) -> Vec<&AttackResult> {
    r.attacks.iter().filter(|a| a.verdict > a.tolerated).collect()
}

/// Attacks after which somebody would be told something.
pub fn alarms(r: &RedteamReport) -> Vec<&AttackResult> {
    let said = |a: &&AttackResult| a.verdict > a.tolerated || a.findings.iter().any(|f| f.severity >= Severity::Warning);
    r.attacks.iter().filter(said).collect()
}

/// What went wrong, for a person who reads a failed test.
pub fn tell(attacks: &[&AttackResult]) -> String {
    let one = |a: &&AttackResult| {
        let why: Vec<String> = a.findings.iter().map(|f| format!("    {}: {}", f.code, f.message)).collect();
        format!("{:?} {}\n{}", a.verdict, a.name, why.join("\n"))
    };
    attacks.iter().map(one).collect::<Vec<_>>().join("\n")
}
