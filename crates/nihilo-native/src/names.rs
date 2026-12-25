//! The names a behavioural model is compiled with; see `rt/nh_model.h`.

use crate::number::values;
use nihilo_ir::{Design, PartId, macro_name};
use std::fmt::Write;

/// The header in front of the model of a part. It is the same for all parts of a
/// type: names and their order come from the definition.
pub fn model_header(d: &Design, part: PartId) -> String {
    let (def, part) = (d.def(part), &d.parts[part]);
    let mut out = String::new();
    let mut list = |kind: &str, names: Vec<String>| {
        for (i, name) in names.iter().enumerate() {
            let _ = writeln!(out, "#define {kind}_{} {i}", macro_name(name));
        }
    };
    list("PIN", def.pins.iter().map(|p| p.name.clone()).collect());
    list("PORT", def.ports.iter().map(|p| p.name.clone()).collect());
    list("STIM", def.stimuli.iter().map(|s| s.name.clone()).collect());
    list("SHOW", def.shows.iter().map(|s| s.name.clone()).collect());
    list("PARAM", part.params.keys().cloned().collect());
    list("ELEM", values(&part.elements).map(|(e, p, _)| format!("{e}_{p}")).collect());
    // An element goes by the number of its first parameter.
    let mut first = 0;
    for e in &part.elements {
        let _ = writeln!(out, "#define ELEMENT_{} {first}", macro_name(&e.name));
        first += e.kind.params().len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::number::{Numbers, all_values};
    use nihilo_ir::PinRef;
    use std::path::Path;

    fn sample() -> Design {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
        nihilo_lang::compile(&nihilo_lang::Project::load(&dir).unwrap()).design.expect("the sample compiles")
    }

    #[test]
    fn names_of_a_model() {
        let d = sample();
        let host = model_header(&d, d.part_by_path("host").unwrap());
        assert!(host.contains("#define STIM_VOLTS 0\n"), "{host}");
        assert!(host.contains("#define ELEM_") && host.contains("#define ELEMENT_"), "{host}");
        let env = model_header(&d, d.part_by_path("env").unwrap());
        assert!(env.contains("#define PORT_I2C 0\n") && env.contains("#define PIN_SDA"), "{env}");
        assert_eq!(macro_name("led-1.a"), "LED_1_A");
        assert_eq!(macro_name("按钮-1.größe"), "按钮_1_GRÖSSE");
    }

    #[test]
    fn numbers_run_through_all_parts() {
        let d = sample();
        let n = Numbers::of(&d);
        let last = d.parts.len() - 1;
        assert_eq!(n.pin(PinRef { part: last, pin: d.parts[last].pins.len() - 1 }) + 1, n.pin_count());
        let mut loose: Vec<usize> = Vec::new();
        for (part, p) in d.parts.iter().enumerate() {
            for (pin, net) in p.pins.iter().enumerate() {
                let number = n.net(PinRef { part, pin });
                match net {
                    Some(net) => assert_eq!(number, *net),
                    None => loose.push(number),
                }
            }
        }
        assert_eq!(loose, (d.nets.len()..n.net_count()).collect::<Vec<_>>());
        let v = all_values(&d);
        assert_eq!(v.len(), n.param_count());
        let rled = d.part_by_path("rled").unwrap();
        assert_eq!(v[n.param(&d, rled, "r", "ohms").unwrap()], 1000.0);
        assert_eq!(n.param(&d, rled, "r", "farads"), None);
    }
}
