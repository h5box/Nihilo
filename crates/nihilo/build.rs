//! What a layout, a solid or a proof follows from besides its source, see `made_by.rs`.

#[path = "../nihilo-lab/made_by.rs"]
mod made_by;

fn main() {
    println!("cargo::rerun-if-changed=../nihilo-lab/made_by.rs");
    made_by::write(&[
        ("LAYOUT", &["nihilo-fab"], &["src/stages/laid.rs"]),
        ("JUDGED", &["nihilo-fab", "nihilo-physics"], &["src/stages/judged.rs", "src/known.rs"]),
        ("SOLIDS", &["nihilo-solid"], &["src/solids.rs", "src/weighed.rs"]),
        ("SKINS", &["nihilo-solid", "nihilo-motion"], &["src/dressed.rs"]),
        ("RANGES", &["nihilo-solid", "nihilo-motion"], &["src/hits.rs"]),
        ("STOPS", &["nihilo-check"], &[]),
    ]);
}
