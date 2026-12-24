//! `test/jig.md`: how the test jig is printed, put together, wired and used.

use nihilo_fab::markdown::Page;
use nihilo_ir::*;
use nihilo_lab::plan::{serial_volts, to_people, tool, unfelt};
use nihilo_mech::{Solid, how_to_print};

/// For the printed parts `jig`, which hold a board on the contacts of `plan`. `c` tells what
/// the plan finds.
pub fn sheet(d: &Design, plan: &TestPlan, c: &Coverage, jig: &[Solid]) -> String {
    let mut p = Page::default();
    p.title(1, &format!("The test jig for {} {}", d.name, d.version));
    p.say(
        "It holds a finished board on spring contacts, and `test.py` leads through the test. Its dimensions come from data sheets; nobody has \
         built this one yet. So print the bed first and try a receptacle and a board in it before you print the rest.",
    );

    p.title(2, "Print");
    p.table(["file", "on the printer"], jig.iter().map(|s| [format!("`{}.stl`", s.name), how_to_print(&s.name).into()]));
    p.say("A nozzle of 0.4 mm, layers of 0.2 mm, no supports, any stiff plastic. The `.step` files are the same parts for a CAD program.");

    p.title(2, "Buy");
    let count = plan.probes.len();
    p.table(
        ["what", "such as", "pieces"],
        [
            ["spring contact of the size P75, head no wider than 1.5 mm", "ECT IP40, Smiths Interconnect S-1", &count.to_string()],
            ["receptacle for it, R75, with a cup for the wire", "ECT SR40, Smiths Interconnect R-1", &count.to_string()],
        ]
        .map(|row| row.map(String::from)),
    );
    let with = instruments(d, plan);
    if !with.is_empty() {
        p.say("Besides these, the test needs");
        p.list(with);
    }

    p.title(2, "Put it together");
    let (below, above): (Vec<&Probe>, Vec<&Probe>) = plan.probes.iter().partition(|p| p.from_below);
    let names = |all: &[&Probe]| all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
    let mut steps = Vec::new();
    if !below.is_empty() {
        steps.push(format!(
            "Press a receptacle into every hole of the bed from above, until it is flush with the ring around the hole: {}. A drop of glue \
             holds one that is loose.",
            names(&below)
        ));
        steps.push("Solder the wires on, lead them through the gap in the foot, and lay the bed into the foot.".into());
    }
    if !above.is_empty() {
        let same = if below.is_empty() { "" } else { " in the same way" };
        steps.push(format!(
            "Press the receptacles for {} into the clamp{same}, from the side that comes down on the board, and solder their wires on.",
            names(&above)
        ));
        if below.is_empty() {
            steps.push("Lay the bed into the foot.".into());
        }
    }
    steps.push("Push the contacts into the receptacles.".into());
    p.list(steps);

    p.title(2, "Wire it");
    p.say("Places are counted from the lower left corner of the board, seen from the component side.");
    let mm = |v: f64| format!("{:.1}", v + 0.0);
    let row = |c: &Probe| {
        let side = if c.from_below { "below" } else { "above" };
        let place = format!("{} mm, {} mm, from {side}", mm(c.at_mm.0), mm(c.at_mm.1));
        [c.name.clone(), d.nets[c.net].name.clone(), place, leads_to(d, plan, c.net).join("; ")]
    };
    p.table(["contact", "touches", "at", "leads to"], plan.probes.iter().map(row));

    p.title(2, "Use it");
    p.list(
        [
            "Lay the board into the pocket, component side up. Put the clamp over the four posts, press it down, and push the two keys through \
             the posts from the front.",
            "Does the clamp not go down? Then the board lies the wrong way round. Do not force it.",
            "`python3 test.py` in this folder leads through the test and keeps the list of the boards.",
        ]
        .into_iter()
        .chain((!plan.around.is_empty()).then_some(
            "It first asks what there is beside the jig, and holds what the board measures against that. Let the boards lie in the same air \
             for half an hour before, and keep the jig out of the sun and away from fans and heaters.",
        ))
        .map(String::from),
    );

    let unfelt = unfelt(d, c);
    if !unfelt.is_empty() {
        p.title(2, "Then plug in a real cable");
        p.say("The jig touches the board and not what is plugged into it. A board passes although one of these contacts is not soldered:");
        p.list(unfelt.iter().map(|u| format!("{}: {}", u.plug, u.contacts.join(", "))));
        let turns: Vec<&str> = unfelt.iter().filter(|u| u.turns).map(|u| u.plug.as_str()).collect();
        let both = match &turns[..] {
            [] => String::new(),
            plugs => format!(" Into {} both ways round: each way has contacts of its own.", plugs.join(" and ")),
        };
        p.say(format!(
            "So plug a real cable into every one of them on every finished device, and see that the device works with it.{both}"
        ));
    }
    p.text()
}

/// What stands beside the jig and is wired to it.
fn instruments(d: &Design, plan: &TestPlan) -> Vec<String> {
    let actions = || plan.steps.iter().map(|s| &s.action);
    let supply = |a: &TestAction| match a {
        TestAction::Power { volts, limit_amps, .. } => {
            let (volts, amps) = (format_si(*volts, Unit::Volt), format_si(*limit_amps, Unit::Ampere));
            Some(format!("a power supply that gives {volts} and can limit its current to {amps}"))
        }
        _ => None,
    };
    let mut out: Vec<String> = actions().filter_map(supply).collect();
    if actions().any(|a| matches!(a, TestAction::MeasureOhms { .. })) {
        out.push(
            "a multimeter that measures resistances with less than 0.3 V, for with more the chips begin to conduct: `test.py --help` \
             tells how to find out"
                .into(),
        );
    } else if actions().any(|a| matches!(a, TestAction::MeasureFarads { .. } | TestAction::MeasureVolts { .. })) {
        out.push("a multimeter".into());
    }
    if plan.serial.is_some() {
        let level = serial_volts(d).map_or(String::new(), |v| format!(" for signals of {}", format_si(v, Unit::Volt)));
        out.push(format!("a USB-serial adapter{level}"));
    }
    if actions().any(|a| matches!(a, TestAction::Flash { .. })) {
        out.push(match tool(d).and_then(|command| command.split_whitespace().next()) {
            Some(program) => format!("a programmer that `{program}` works with"),
            None => "the programmer of the chip".into(),
        });
    }
    out.extend(plan.around.iter().map(|a| {
        let (symbol, scale) = to_people(a.unit);
        let within = format!("{} {symbol}", a.ask.within * scale);
        format!("something that measures the {} to within {}: without it a sensor that is far off passes", a.ask.what, within.trim())
    }));
    out
}

/// Where the wires of a contact go.
fn leads_to(d: &Design, plan: &TestPlan, net: NetId) -> Vec<String> {
    let actions = || plan.steps.iter().map(|s| &s.action);
    let mut out = Vec::new();
    if net == d.ground {
        out.push("minus of the supply, and the ground of everything else".to_string());
    }
    let fed = actions().find_map(|a| match a {
        TestAction::Power { net: n, volts, .. } if *n == net => Some(*volts),
        _ => None,
    });
    out.extend(fed.map(|volts| format!("plus of the supply, {}", format_si(volts, Unit::Volt))));
    if let Some(s) = &plan.serial {
        out.extend((s.tx == net).then(|| "RX of the serial adapter".into()));
        out.extend((s.rx == Some(net)).then(|| "TX of the serial adapter".into()));
    }
    if actions().any(|a| matches!(a, TestAction::Flash { net: n, .. } if *n == net)) {
        out.push("the tool that writes the firmware".into());
    }
    if out.is_empty() {
        out.push("the meter, when the script asks for it".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    #[test]
    fn every_contact_has_its_wire() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let net = |name: &str| d.net_by_name(name).unwrap_or_else(|| panic!("no net {name}"));
        let at = |part: &str, pin: &str| d.net_of(d.part_by_path(part).unwrap(), pin).unwrap();
        let (tx, rx, program) = (at("link", "P2"), at("link", "P3"), at("mcu", "PD1"));
        let nets = [d.ground, net("VBUS"), net("V3V3"), program, tx, rx];
        let probe =
            |(i, net): (usize, &NetId)| Probe { name: format!("P{}", i + 1), net: *net, at_mm: (5.0 + i as f64, 8.25), from_below: i != 3 };
        let step = |action| TestStep { name: String::new(), action };
        let plan = TestPlan {
            probes: nets.iter().enumerate().map(probe).collect(),
            serial: Some(SerialPort { tx, rx: Some(rx), baud: 115200 }),
            steps: vec![
                step(TestAction::Power { net: nets[1], volts: 5.0, limit_amps: 0.2 }),
                step(TestAction::MeasureVolts { net: nets[2], min: 3.2, max: 3.4 }),
                step(TestAction::Flash { net: program, image: "sentinel.bin".into(), sha256: String::new() }),
            ],
            ..TestPlan::default()
        };
        let c = Coverage::default();
        assert!(!sheet(&d, &plan, &c, &[]).contains("beside the jig"), "nothing depends on that");
        let ask = Ask { what: "warmth beside the jig".into(), what_zh: String::new(), within: 0.08 };
        let around = Around { name: "warmth".into(), unit: Unit::Percent, usual: 0.45, range: Range::new(0.1, 0.9), ask };
        let plan = TestPlan { around: vec![around], ..plan };
        let text = sheet(&d, &plan, &c, &[]);
        assert!(!text.contains("real cable"), "every contact is felt");
        assert!(text.contains("It first asks what there is beside the jig"), "{text}");
        for line in [
            "| P1 | GND | 5.0 mm, 8.2 mm, from below | minus of the supply, and the ground of everything else |",
            "| P2 | VBUS | 6.0 mm, 8.2 mm, from below | plus of the supply, 5V |",
            "| P3 | V3V3 | 7.0 mm, 8.2 mm, from below | the meter, when the script asks for it |",
            "from above | the tool that writes the firmware |",
            "from below | RX of the serial adapter |",
            "from below | TX of the serial adapter |",
            "Press the receptacles for P4 into the clamp in the same way",
            "| 6 |",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // Whoever buys the contacts buys the instruments at the same time.
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for thing in [
            "- a power supply that gives 5V and can limit its current to 200mA",
            "- a multimeter",
            "- a USB-serial adapter for signals of 3.3V",
            "- a programmer that `wlink` works with",
            "- something that measures the warmth beside the jig to within 8 %",
        ] {
            assert!(flat.contains(thing), "{thing}\n{text}");
        }
        assert!(!flat.contains("resistances with less than"), "nobody measures any here: {text}");
        // One that is reached from above only needs no bed with contacts, and who only measures
        // resistances needs a meter for that and nothing else.
        let ohms = step(TestAction::MeasureOhms { from: nets[1], to: nets[0], min: 1e3, max: 1e6 });
        let above = TestPlan { probes: plan.probes[3..4].to_vec(), steps: vec![ohms], serial: None, ..plan };
        let text = sheet(&d, &above, &c, &[]);
        assert!(text.contains("Lay the bed into the foot."));
        assert!(text.contains("resistances with less than") && !text.contains("power supply") && !text.contains("programmer"), "{text}");
    }

    /// What the jig cannot feel somebody has to try by hand, and the sheet says so.
    #[test]
    fn contacts_that_only_a_cable_reaches() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let open = |part: &str, pin: &str| {
            let part = d.part_by_path(part).unwrap();
            Fault::Open { pin: PinRef { part, pin: d.def(part).pins.iter().position(|p| p.name == pin).unwrap() } }
        };
        let faults = vec![
            (open("link", "P1"), Some(3)),
            (open("link", "P2"), None),
            (open("usb.j", "CC1"), None),
            (open("usb.j", "VBUS"), None),
            (open("usb.j", "SBU1"), None),
            (open("mcu", "PD1"), None),
        ];
        let c = Coverage { reasons: vec![String::new(); faults.len()], faults, harmless: vec![4] };
        let text = sheet(&d, &TestPlan::default(), &c, &[]);
        let end = text.split("## Then plug in a real cable").nth(1).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(end.contains("(link): P2 ") && end.contains("(usb.j): CC1, VBUS "), "{end}");
        assert!(end.contains("into every one of them on every finished device") && end.contains("(usb.j) both ways round"), "{end}");
        let only_link = Coverage { harmless: vec![2, 3, 4], ..c };
        assert!(!sheet(&d, &TestPlan::default(), &only_link, &[]).contains("both ways"));
    }
}
