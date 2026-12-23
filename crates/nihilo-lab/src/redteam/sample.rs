//! A device for the unit tests of these modules.

use nihilo_ir::Design;
use nihilo_lang::{Project, compile};

/// The healthy device of `tests/redteam` with every `from` replaced.
pub fn healthy(changes: &[(&str, &str)]) -> Design {
    let mut text = include_str!("../../tests/redteam/healthy.nhl").to_string();
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "`{from}`");
        text = text.replace(from, to);
    }
    let mut p = Project::detached();
    p.overlay.insert(p.manifest.device.hardware.clone(), text);
    let c = compile(&p);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}
