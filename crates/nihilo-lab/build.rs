//! What the results of this crate follow from besides the device, see `made_by.rs`.

mod made_by;

fn main() {
    println!("cargo::rerun-if-changed=made_by.rs");
    made_by::write(&[("LAB", &["nihilo-lab"], &[])]);
}
