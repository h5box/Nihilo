//! Motors, batteries and cables: delivered with the device, not soldered to its board.

use nihilo_ir::{Design, Diag};
use nihilo_lang::{Package, Project, compile};

const MOTOR: &str = r#"
part Motor {
    class motor
    off-board
    brief "motor with brushes"
    mass 17.5g
    source { maker "Works"; mpn "M-130"; supplier "Motor shop"; price 1.20USD }
    pin 1 A passive max 800mA
    pin 2 B passive max 800mA
    model { resistor r A B ohms 10ohm }
    body 20mm x 25mm x 15mm
}
"#;

const WIRED: &str =
    "motor: Motor\nplug: Header4\nmotor.A -- V5\nmotor.B -- GND\nplug.P1 -- V5\nplug.P2 -- GND\nv: Res(1k)\nv.A -- V5\nv.B -- GND";

fn built(part: &str, body: &str, board: &str) -> Result<Design, String> {
    let mut p = Project::detached();
    let files = [("package.nhl".to_string(), format!("package \"1.0.0\"\n{part}").into_bytes().into())].into();
    p.registry.insert(Package { path: "own/motor".into(), files });
    let main = format!(
        "use own/motor\nuse connector/header\ndevice D {{\nnet V5 5V\nnet GND ground\n{body}\nboard {{ size 40mm x 40mm; {board} }}\nlimits {{ quantity 3 }}\n}}"
    );
    p.overlay.insert("hw/main.nhl".into(), main);
    let c = compile(&p);
    let errors: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    match (c.design, &errors[..]) {
        (Some(d), []) => Ok(d),
        (_, all) => Err(all.iter().map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>().join("\n")),
    }
}

#[test]
fn it_is_bought_and_not_placed() {
    let d = built(MOTOR, WIRED, "").unwrap();
    let motor = d.part_by_path("motor").unwrap();
    assert!(!d.real_parts().any(|(id, _)| id == motor));
    assert!(d.delivered_parts().any(|(id, _)| id == motor));
    assert_eq!((d.def(motor).mass_g, d.parts[motor].elements.len()), (Some(17.5), 1));
    let bom = d.bom(3);
    let line = bom.iter().find(|l| l.source.mpn == "M-130").unwrap();
    assert_eq!((line.buy, line.usd, line.source.supplier.as_deref()), (3, Some(3.0 * 1.2), Some("Motor shop")));
}

/// It stays in the circuit; nobody buys it, and what it is worth is still known.
#[test]
fn what_is_there_already_costs_nothing() {
    let owned = WIRED.replace("motor: Motor", "motor: Motor { owned }").replace("v: Res(1k)", "v: Res(1k) { owned; near plug }");
    let d = built(MOTOR, &owned, "").unwrap();
    let bom = d.bom(3);
    let line = bom.iter().find(|l| l.source.mpn == "M-130").unwrap();
    assert_eq!((line.count, line.buy, line.unit_usd, line.usd), (1, 0, Some(1.2), Some(0.0)));
    let (v, plug) = (d.part_by_path("v").unwrap(), d.part_by_path("plug").unwrap());
    // The assembler has no way to get it.
    assert_eq!([v, plug].map(|p| (d.parts[p].source.owned, d.fitted_by_factory(p))), [(true, false), (false, d.fitted_by_factory(plug))]);
    let plain = built(MOTOR, WIRED, "").unwrap();
    assert!(plain.fitted_by_factory(plain.part_by_path("v").unwrap()));
    let resistor = plain.bom(3).iter().find(|l| l.refdes == ["R1"]).unwrap().usd.unwrap() / 3.0;
    let saved = plain.parts_usd(3).unwrap() - d.parts_usd(3).unwrap();
    assert!((saved - 1.2 - resistor).abs() < 1e-12, "{saved}");
    let wrong = built(MOTOR, &WIRED.replace("motor: Motor", "motor: Motor { owned 2 }"), "").unwrap_err();
    assert!(wrong.starts_with("E021"), "{wrong}");
}

#[test]
fn it_has_no_place() {
    for place in ["place motor at 10mm 10mm", "place v near motor.A", "place v near motor"] {
        assert_eq!(built(MOTOR, WIRED, place).unwrap_err(), "E044 motor is an off-board part, it is not on the board", "{place}");
    }
}

#[test]
fn what_cannot_be_meant() {
    for (from, to, says) in [
        ("supplier \"Motor shop\";", "", "E022 part Motor is off-board, so its source needs the `supplier` that sells it"),
        (
            "    body",
            "    footprint \"M\" { dual 2 pitch 1mm span 5mm pad 0.5mm x 1mm }\n    body",
            "E022 part Motor is off-board, so it has no footprint",
        ),
        ("    body", "    need decoupling A 100nF\n    body", "E022 part Motor is off-board: nothing on the board can lie near it"),
        ("    body", "    opening plug 5mm x 5mm\n    body", "E022 part Motor is off-board: the enclosure opens for what is on the board"),
        ("mass 17.5g", "mass 0g", "E021"),
        ("mass 17.5g", "mass 17.5mm", "E021"),
    ] {
        assert!(MOTOR.contains(from));
        let said = built(&MOTOR.replacen(from, to, 1), WIRED, "").unwrap_err();
        assert!(said.lines().any(|l| l.starts_with(says)), "{to}: {said}");
    }
}
