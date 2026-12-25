//! `nihilo import` with files as KiCad and SPICE have them, made for this test.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;

const SYMBOLS: &str = r#"(kicad_symbol_lib (version 20231120) (generator "kicad_symbol_editor")
  (symbol "SENSE-1" (pin_names (offset 1.016)) (in_bom yes) (on_board yes)
    (property "Reference" "U" (at 0 5 0) (effects (font (size 1.27 1.27))))
    (property "Value" "SENSE-1" (at 0 -5 0))
    (property "Datasheet" "https://example.com/sense.pdf" (at 0 0 0))
    (property "Description" "A \"sensor\" for one line" (at 0 0 0))
    (symbol "SENSE-1_0_1" (rectangle (start -5 5) (end 5 -5)))
    (symbol "SENSE-1_1_1"
      (pin power_in line (at 0 7 270) (length 2) (name "3.3V" (effects)) (number "1" (effects)))
      (pin power_in line (at 0 -7 90) (length 2) (name "GND" (effects)) (number "2" (effects)))
      (pin passive line (at 0 -7 90) (length 2) hide (name "GND" (effects)) (number "5" (effects)))
      (pin input inverted (at -7 0 0) (length 2) (name "~{EN}" (effects)) (number "3" (effects)))
      (pin open_collector line (at 7 0 180) (length 2) (name "SDA{slash}OUT" (effects)) (number "4" (effects))))
    (symbol "SENSE-1_1_2"
      (pin input line (at -7 0 0) (length 2) (name "DRAWN_TWICE" (effects)) (number "3" (effects)))))
  (symbol "SENSE-2" (extends "SENSE-1") (property "Value" "SENSE-2" (at 0 0 0)))
  (symbol "DIODE" (property "Reference" "D" (at 0 0 0))
    (symbol "DIODE_1_1"
      (pin input line (at 0 0 0) (length 2) (name "K") (number "1"))
      (pin passive line (at 0 0 0) (length 2) (name "A") (number "2")))))
"#;

const FOOTPRINT: &str = r#"(footprint "SOT-5" (version 20240108) (layer "F.Cu") (attr smd)
  (fp_text reference "REF**" (at 0 -3) (layer "F.SilkS"))
  (fp_line (start -2 -1.8) (end 2 -1.8) (layer "F.CrtYd") (width 0.05))
  (fp_line (start 2 -1.8) (end 2 2.2) (layer "F.CrtYd") (width 0.05))
  (fp_line (start 2 2.2) (end -2 2.2) (layer "F.CrtYd") (width 0.05))
  (pad "1" smd roundrect (at -1.1 -0.95) (size 1.2 0.6) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25))
  (pad "2" smd rect (at -1.1 0) (size 1.2 0.6) (layers "F.Cu" "F.Mask"))
  (pad "3" smd rect (at -1.1 0.95 90) (size 0.6 1.2) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "4" thru_hole oval (at 1.1 0.95) (size 1.6 2) (drill oval 0.8 1.2) (layers "*.Cu" "*.Mask"))
  (pad "5" smd rect (at 1.1 -0.95) (size 1.2 0.6) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "5" smd rect (at 3 -0.95) (size 0.8 0.8) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "5" thru_hole circle (at 3.2 -0.95) (size 0.5 0.5) (drill 0.2) (layers "*.Cu"))
  (pad "5" smd rect (at 3.1 -0.95) (size 2 2) (layers "B.Cu"))
  (pad "" smd rect (at 0 0) (size 0.4 0.4) (layers "F.Paste"))
  (pad "" np_thru_hole circle (at 0 1.5) (size 0.65 0.65) (drill 0.65) (layers "*.Cu" "*.Mask")))
"#;

const TWO_PADS: &str = r#"(footprint "TWO"
  (pad "1" smd rect (at -1.5 0) (size 1 1) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "2" smd rect (at 1.5 0) (size 1 1) (layers "F.Cu" "F.Paste" "F.Mask")))
"#;

const MODEL: &str = "* a diode\n.MODEL DX D(IS=2.52n RS = 568m N=1.752 ; the rest\n+ CJO=4p BV=110 TT=20n M=.4)\n";

fn begun(name: &str) -> Dir {
    let dir = Dir::new(name);
    assert_eq!(nihilo(&dir.0, &["init", "--name", "thing"])["ok"], true);
    for (file, text) in [("s.kicad_sym", SYMBOLS), ("f.kicad_mod", FOOTPRINT), ("two.kicad_mod", TWO_PADS), ("d.lib", MODEL)] {
        std::fs::write(dir.0.join(file), text).unwrap();
    }
    dir
}

fn import(dir: &Dir, package: &str, name: &str, footprint: &str, spice: Option<&str>) -> Value {
    let at = |f: &str| dir.0.join(f).display().to_string();
    let (symbol, footprint) = (at("s.kicad_sym"), at(footprint));
    let mut args = vec!["import", package, "--symbol", &symbol, "--name", name, "--footprint", &footprint];
    let spice = spice.map(at);
    args.extend(spice.iter().flat_map(|s| ["--spice", s.as_str()]));
    nihilo(&dir.0, &args)
}

fn written(dir: &Dir, package: &str) -> String {
    std::fs::read_to_string(dir.0.join(format!("packages/{package}/package.nhl"))).unwrap()
}

/// KiCad counts y downwards, turns pads, draws a second style with the same pins and derives symbols from others.
#[test]
fn a_symbol_and_a_footprint_become_a_package() {
    let dir = begun("import-both");
    let v = import(&dir, "my/sense", "SENSE-2", "f.kicad_mod", None);
    assert_eq!(v["ok"], true, "{v:#}");
    let text = written(&dir, "my/sense");
    for line in [
        "part Sense2 {",
        "brief \"A 'sensor' for one line\"",
        "pin 1 \"3_3V\" power-in",
        "pin 2 5 \"5_2\" GND ground",
        "pin 3 nEN input supply \"3_3V\"",
        "pin 4 \"SDA/OUT\" open-drain supply \"3_3V\"",
        "mpn \"SENSE-2\"; datasheet \"https://example.com/sense.pdf\"",
        "pad 1 smd roundrect 1.2mm x 0.6mm at -1.1mm 0.95mm\n",
        "pad 2 smd rect 1.2mm x 0.6mm at -1.1mm 0mm no-paste\n",
        "pad 3 smd rect 1.2mm x 0.6mm at -1.1mm -0.95mm\n",
        "pad 4 tht oval 1.6mm x 2mm at 1.1mm -0.95mm drill 0.8mm x 1.2mm\n",
        "pad \"5_2\" smd rect 0.8mm x 0.8mm at 3mm 0.95mm\n",
        "hole 0.65mm at 0mm -1.5mm\n",
        "courtyard 4mm x 4mm at 0mm -0.2mm\n",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    assert!(!text.contains("DRAWN_TWICE"), "the second style\n{text}");
    let look = v["result"]["look_at"].as_array().unwrap();
    let told = |w: &str| look.iter().any(|l| l.as_str().unwrap().contains(w));
    assert!(look.len() == 3 && told("in a pad for heat") && told("without copper") && told("on the other side"), "{look:?}");
    // KiCad does not say how long a lead is, and the compiler asks.
    let open = v["result"]["open"].as_array().unwrap();
    assert!(open.len() == 1 && open[0].as_str().unwrap().contains("how far the leads reach"), "{open:?}");
    let again = import(&dir, "my/sense", "SENSE-2", "f.kicad_mod", None);
    assert_eq!(codes(&again), ["E031"], "{again:#}");
}

/// The device blocks and conducts with the numbers of the model: 0.94 mA through 4.7k by hand, n Vt ln(I / Is + 1) + I rs = 0.578 V.
#[test]
fn a_model_of_spice_becomes_an_element() {
    let dir = begun("import-spice");
    let v = import(&dir, "my/diode", "DIODE", "two.kicad_mod", Some("d.lib"));
    assert_eq!(v["ok"], true, "{v:#}");
    let text = written(&dir, "my/diode");
    assert!(text.contains("model { diode d A K is 2.52e-9A rs 5.68e-1ohm n 1.752e0 cj 4e-12F bv 1.1e2V }"), "{text}");
    let look = v["result"]["look_at"].to_string();
    assert!(look.contains("TT, M are left out"), "{look}");
    assert_eq!(v["result"]["open"], serde_json::json!([]), "{v:#}");
    let device = "use my/diode\nuse passive\nuse world/bench-supply\n\ndevice Thing {\n    net V 5V\n    net GND ground\n    net A\n    \
        V -- r: Res(4.7k) -- A\n    A -- d: Diode -- GND\n    harness {\n        s: BenchSupply\n        s.P -- V\n        s.N -- GND\n    }\n\
        board { test-points none }\n}\nscenario on for 10ms {\n    set s.volts 5V\n    expect volts A 0.573V..0.583V from 5ms\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), device.replace("A -- d: Diode -- GND", "d: Diode\n    d.A -- A\n    d.K -- GND")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"thing\"\nversion = \"1.0.0\"\nhardware = \"hw/main.nhl\"\n").unwrap();
    let played = nihilo(&dir.0, &["sim"]);
    assert_eq!(played["result"]["runs"][0]["passed"], true, "{played:#}");
}

#[test]
fn what_cannot_be_taken_over_is_told() {
    let dir = begun("import-wrong");
    let put = |file: &str, text: &str| std::fs::write(dir.0.join(file), text).unwrap();
    put("cut.kicad_mod", &FOOTPRINT[..400]);
    put("turned.kicad_mod", &TWO_PADS.replace("(at -1.5 0)", "(at -1.5 0 45)"));
    put("back.kicad_mod", &TWO_PADS.replace("F.Cu", "B.Cu"));
    put("nan.kicad_mod", &TWO_PADS.replace("(size 1 1)", "(size NaN 1)"));
    put("deep.kicad_mod", &"(".repeat(100_000));
    put("sub.lib", ".subckt DX A K\n.ends\n");
    put("mos.lib", ".model MX NMOS(VTO=2)\n");
    put("none.lib", "* nothing\n");
    for (footprint, spice) in [
        ("cut.kicad_mod", None),
        ("turned.kicad_mod", None),
        ("back.kicad_mod", None),
        ("nan.kicad_mod", None),
        ("deep.kicad_mod", None),
        ("s.kicad_sym", None),
        ("two.kicad_mod", Some("sub.lib")),
        ("two.kicad_mod", Some("mos.lib")),
        ("two.kicad_mod", Some("none.lib")),
    ] {
        let v = import(&dir, "my/diode", "DIODE", footprint, spice);
        assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec!["E005"]), "{footprint} {spice:?}: {v:#}");
    }
    assert_eq!(codes(&import(&dir, "my/x", "NOBODY", "two.kicad_mod", None)), ["E005"]);
    assert_eq!(codes(&import(&dir, "My/../x", "DIODE", "two.kicad_mod", None)), ["E021"]);
    assert_eq!(codes(&import(&dir, "my/x", "DIODE", "absent", None)), ["T001"]);
    assert!(!dir.0.join("packages").exists());
}
