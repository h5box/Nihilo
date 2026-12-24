//! Devices that bring packages of their own: their names are the same in both, what they do is not.

mod machines;

use machines::{made, written};
use nihilo_ir::Fidelity;

const DEVICE: &str = "use passive, world/bench-supply, test/source, test/alias
device NAME {
    net V3V3 3.3V
    net GND ground
    net FIRST
    net SECOND
    first: Source
    first.VDD -- V3V3
    first.VSS -- GND
    first.OUT -- FIRST -- r1: Res(10k) -- GND
    second: Alias
    second.VDD -- V3V3
    second.VSS -- GND
    second.OUT -- SECOND -- r2: Res(10k) -- GND
    harness {
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
    }
    limits { supply-current 10mA }
}
";
/// A part in a package of its own, whose model lies here or elsewhere.
fn package(part: &str, model: &str) -> String {
    format!(
        "package \"1.0.0\"\nbrief \"A pin that is high or low\"\nuse model/level, test/source\npart {part} {{
    class logic
    pin 1 VDD power-in operating 1.8V..5.5V
    pin 2 VSS ground
    pin 3 OUT output supply VDD drive 50ohm
    pin 4 NC no-connect
    behavior \"{model}\" {{ symbol source; supply VDD on 1.5V off 1.4V }}
    source {{ maker \"None\"; mpn \"SOURCE\"; by-hand; price 1USD; as-of \"2026-12-24\"; datasheet \"https://example.com/source.pdf\" }}
    footprint \"SOURCE\" {{ dual 4 pitch 1mm span 4mm pad 1mm x 0.6mm }}
    body 3mm x 3mm x 1mm
}}
"
    )
    .replace(if part == "Source" { ", test/source" } else { "" }, "")
}
const MODEL: &str = "#include \"nh_model.h\"
#include \"model/level/level.h\"

static void power(nh_part *p, void *memory, bool on) {
    (void)memory;
    nh_drive(p, PIN_OUT, on && LEVEL ? NH_HIGH : NH_LOW);
}

const nh_model source = {.name = \"source\", .power = power};
";

/// A model that includes something of another package, and one that is another package's as a whole.
#[test]
fn models_of_packages_that_need_others() {
    let device = |name: &str, level: u8| {
        let level_h = format!("#include \"model/level/deeper.h\"\n#define LEVEL (DEEPER + {level})\n");
        vec![
            (format!("{name}/nihilo.toml"), format!("[device]\nname = \"{name}\"\n")),
            (format!("{name}/hw/main.nhl"), DEVICE.replace("NAME", &(name[..1].to_uppercase() + &name[1..]))),
            (format!("{name}/packages/model/level/package.nhl"), "package \"1.0.0\"\nbrief \"High or low\"\n".into()),
            (format!("{name}/packages/model/level/level.h"), level_h),
            (format!("{name}/packages/model/level/deeper.h"), "#define DEEPER 0\n".into()),
            (format!("{name}/packages/test/source/package.nhl"), package("Source", "source.c")),
            (format!("{name}/packages/test/source/source.c"), MODEL.into()),
            (format!("{name}/packages/test/alias/package.nhl"), package("Alias", "test/source/source.c")),
        ]
    };
    let machine = "use up, down
machine Both { u: Up; d: Down; v: Up }
scenario on for 1ms { set u/bench.volts 3.3V; set d/bench.volts 3.3V; set v/bench.volts 3.3V }
";
    let mut files = vec![("nihilo.toml".to_string(), "[machine]\nname = \"both\"\n".to_string()), ("hw/main.nhl".into(), machine.into())];
    files.extend(device("up", 1));
    files.extend(device("down", 0));
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let made = made(&written("machine-packages", &files));
    let nets = ["u/FIRST", "u/SECOND", "v/FIRST", "v/SECOND", "d/FIRST", "d/SECOND"];
    let played = made.play(&made.machine.scenarios[0], Fidelity::Fast, &nets);
    let ends: Vec<bool> = played.report.nodes[0].waves.iter().map(|w| w.points.last().unwrap().1 > 1.5).collect();
    assert_eq!(ends, [true, true, true, true, false, false]);
}
