//! Whoever begins with a template begins with a device that a factory can build: `fab` refuses one that its own attacks
//! damage, and says so only after many minutes.

mod cli;

use cli::{Dir, nihilo};

fn gets_to_the_factory(from: &str) {
    let dir = Dir::new(&format!("fab-{from}"));
    let made = nihilo(&dir.0, &["init", "mine", "--from", from]);
    assert_eq!(made["ok"], true, "{made:#}");
    let made = nihilo(&dir.0.join("mine"), &["fab"]);
    assert_eq!(made["ok"], true, "{from}: {:#}", made["diagnostics"]);
    assert!(dir.0.join("mine/build/fab/order.md").is_file(), "{from}");
}

#[test]
fn blank() {
    gets_to_the_factory("blank");
}

/// The plug of its cell also fits packs of two cells.
#[test]
fn battery() {
    gets_to_the_factory("battery");
}

#[test]
fn wifi() {
    gets_to_the_factory("wifi");
}

#[test]
fn sentinel() {
    gets_to_the_factory("sentinel");
}

/// A machine of two devices.
#[test]
fn lever() {
    gets_to_the_factory("lever");
}

/// A machine with a motor and printed parts.
#[test]
fn gripper() {
    gets_to_the_factory("gripper");
}

/// Three motors on one wire.
#[test]
fn arm() {
    gets_to_the_factory("arm");
}

/// Nothing holds it but the ground.
#[test]
fn walker() {
    gets_to_the_factory("walker");
}
