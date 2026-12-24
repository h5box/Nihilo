//! What the kinds of circuit elements say about themselves.

use nihilo_ir::ElementKind;

const NAMES: &str = "resistor capacitor inductor diode nmos pmos ldo switch supply load npn pnp opamp sense bridge battery pmsm dcmotor";

#[test]
fn every_kind_agrees_with_itself() {
    for name in NAMES.split(' ') {
        let kind = ElementKind::parse(name).unwrap_or_else(|| panic!("{name} is not known"));
        assert_eq!(kind.name(), name);
        assert!(kind.ways().iter().all(|(a, b)| a != b && *a.max(b) < kind.terminals()), "{name}");
        for (param, usual) in kind.params() {
            if let Some(value) = usual {
                assert_eq!(kind.impossible(param, *value), None, "`{param}` of {name} is {value} when nobody says anything else");
            }
        }
    }
}

#[test]
fn a_motor_has_pairs_of_poles() {
    for (poles, fits) in [(2.0, true), (14.0, true), (42.0, true), (7.0, false), (0.0, false), (2.5, false)] {
        assert_eq!(ElementKind::Pmsm.impossible("poles", poles).is_none(), fits, "{poles}");
    }
}
