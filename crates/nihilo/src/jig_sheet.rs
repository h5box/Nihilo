//! `test/jig.md`: how the test jig is printed, put together, wired and used.

use nihilo_fab::markdown::Page;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_lab::plan::{serial_volts, to_people, tool, unfelt};
use nihilo_mech::{Solid, how_to_print};

/// For the printed parts `jig`, which hold a board on the contacts of `plan`. `c` tells what
/// the plan finds.
pub fn sheet(d: &Design, l: &Layout, plan: &TestPlan, c: &Coverage, jig: &[Solid]) -> String {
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

    wiring(&mut p, "Wire it", d, l, plan);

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

    cables(&mut p, "The jig touches the board and not what is plugged into it.", d, c);
    p.text()
}

/// The same where no jig can be made, for the reasons in `why`.
pub fn without(d: &Design, l: &Layout, plan: &TestPlan, c: &Coverage, why: &[Diag]) -> String {
    let mut p = Page::default();
    p.title(1, &format!("There is no test jig for {} {}", d.name, d.version));
    p.say("The device can be made and tested. But no jig that holds the board on its contacts could be made, so this folder has no parts to print:");
    p.list(why.iter().map(|x| x.message.clone()));
    p.say("Then one of two things.");
    p.title(2, "Either change the board");
    p.say("With this the next `nihilo fab` may make a jig. It is worth it for more than a handful of boards.");
    p.list(why.iter().filter_map(|x| x.help.clone()));
    p.title(2, "Or hold the contacts by hand");
    p.list(
        [
            "Solder a thin wire to every place in the table below, or hold a probe there. Ground, the supply and the serial lines stay \
             connected during the whole test, so solder those.",
            "Lay the board on something that does not conduct, and see that no two wires touch.",
            "`python3 test.py` in this folder leads through the test and keeps the list of the boards. Where it speaks of the jig, it means \
             these wires.",
            "Take the wires off a board that passed.",
        ]
        .map(String::from),
    );
    let with = instruments(d, plan);
    if !with.is_empty() {
        p.say("The test needs");
        p.list(with);
    }
    wiring(&mut p, "Where the wires go", d, l, plan);
    cables(&mut p, "The wires touch the board and not what is plugged into it.", d, c);
    p.text()
}

/// Which contact touches what, and what it leads to.
fn wiring(p: &mut Page, title: &str, d: &Design, l: &Layout, plan: &TestPlan) {
    p.title(2, title);
    p.say("Places are counted from the lower left corner of the board, seen from the component side.");
    let mm = |v: f64| format!("{:.1}", v + 0.0);
    let row = |c: &Probe| {
        let side = if c.from_below { "below" } else { "above" };
        let place = format!("{} mm, {} mm, from {side}", mm(c.at_mm.0), mm(c.at_mm.1));
        [c.name.clone(), pad(d, l, c), d.nets[c.net].name.clone(), place, leads_to(d, plan, c.net).join("; ")]
    };
    p.table(["contact", "touches", "net", "at", "leads to"], plan.probes.iter().map(row));
    if !plan.plugs.is_empty() {
        p.say("These are touched through a plug in the socket, so that the test tells whether the socket is soldered:");
        let wires = plan.plugs.iter().flat_map(|plug| plug.wires.iter().map(|w| (PinRef { part: plug.part, pin: w.0 }, w.1)));
        let row = |(r, net): (PinRef, NetId)| {
            let own = [d.parts[r.part].refdes.clone(), pin_name(d, r), d.nets[net].name.clone()];
            own.into_iter().chain([leads_to(d, plan, net).join("; ")])
        };
        p.table(["plug", "contact", "net", "leads to"], wires.map(|w| row(w).collect::<Vec<_>>().try_into().expect("four")));
        p.say("The other contacts of the plugs need a wire each, too: some steps ask for them.");
    }
}

/// What only a real plug shows.
fn cables(p: &mut Page, why: &str, d: &Design, c: &Coverage) {
    let unfelt = unfelt(d, c);
    if !unfelt.is_empty() {
        p.title(2, "Then plug in a real cable");
        p.say(format!("{why} A board passes although one of these contacts is not soldered:"));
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
    out.extend(plan.plugs.iter().map(|plug| {
        let p = &d.parts[plug.part];
        format!("a plug that fits {} ({}, {}), with a wire at each of its contacts", p.refdes, p.source.maker, p.source.mpn)
    }));
    if actions().any(|a| matches!(a, TestAction::MeasureDrop { .. })) {
        out.push("a multimeter with a setting for diodes, which drives about 1 mA with 3 V at most".into());
    }
    if actions().any(|a| matches!(a, TestAction::MeasureOhms { .. } | TestAction::MeasurePlugs { .. })) {
        out.push(
            "a multimeter that measures resistances with less than 0.3 V, for with more the chips begin to conduct: `test.py --help` \
             tells how to find out"
                .into(),
        );
    } else if actions().any(|a| matches!(a, TestAction::MeasureFarads { .. } | TestAction::MeasureVolts { .. })) {
        out.push("a multimeter".into());
    }
    if let Some((port, can)) = plan.serial.and_then(|s| Some((s, s.can?))) {
        let rate = |hertz: u32| format!("{} Mbit/s", f64::from(hertz) / 1e6);
        let data = if can.fast > 0 { format!(" and CAN FD with data at {}", rate(can.fast)) } else { String::new() };
        let end = if can.resistor {
            "with its resistor of 120 ohm on, for the board has none"
        } else {
            "with its resistor of 120 ohm off, or a board without its own would pass"
        };
        out.push(format!(
            "a USB adapter for CAN at {}{data}, {end}: one that is a serial port with the \
             commands of slcan, such as a CANable 2.0, or on Linux any that shows as a network, `can0`",
            rate(port.baud)
        ));
    } else if plan.serial.is_some_and(|s| s.pair) {
        out.push("a USB adapter for RS-485 that switches between talking and listening by itself".into());
    } else if plan.serial.is_some() {
        let level = serial_volts(d).map_or(String::new(), |v| format!(" for signals of {}", format_si(v, Unit::Volt)));
        out.push(format!("a USB-serial adapter{level}"));
    }
    if let Some(usb) = &plan.usb {
        out.push(format!("a USB cable for data from the computer into {}, whose 5 V wire (red) is cut: the jig feeds the board", usb.plug));
    }
    if actions().any(|a| matches!(a, TestAction::Flash { .. })) {
        let tool = tool(d).and_then(|(command, with)| Some((command.split_whitespace().next()?, with)));
        out.push(match tool {
            Some((program, Some(with))) => format!("a {with}, the programmer that `{program}` works with"),
            Some((program, None)) => format!("a programmer that `{program}` works with"),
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

/// What a contact touches, by the name that is printed beside it.
fn pad(d: &Design, l: &Layout, probe: &Probe) -> String {
    let here = |at: (f64, f64)| (at.0 - probe.at_mm.0).hypot_(at.1 - probe.at_mm.1) < 0.01;
    for p in &l.placements {
        if let Some((pad, ..)) = p.pads(d.footprint(p.part)).find(|(pad, at, _)| here(*at) && d.pad_net(p.part, pad) == Some(probe.net)) {
            let name = &d.parts[p.part].refdes;
            return if d.def(p.part).class == PartClass::TestPoint { name.clone() } else { format!("{name}, pad {}", pad.num) };
        }
    }
    // Bare copper has no name.
    String::new()
}

fn pin_name(d: &Design, r: PinRef) -> String {
    d.def(r.part).pins[r.pin].name.clone()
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
        let (hears, tells, whose) = match s {
            SerialPort { can: Some(_), .. } => ("CAN_H", "CAN_L", "CAN"),
            SerialPort { pair: true, .. } => ("A (D+)", "B (D-)", "serial"),
            _ => ("RX", "TX", "serial"),
        };
        out.extend((s.tx == net).then(|| format!("{hears} of the {whose} adapter")));
        out.extend((s.rx == Some(net)).then(|| format!("{tells} of the {whose} adapter")));
    }
    for a in actions() {
        if let TestAction::Flash { net: data, clock, .. } = a {
            let two = if clock.is_some() { "SWDIO of " } else { "" };
            out.extend((*data == net).then(|| format!("{two}the tool that writes the firmware")));
            out.extend((*clock == Some(net)).then(|| "SWCLK of the tool that writes the firmware".into()));
        }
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
        let nets = [d.ground, net("VBUS"), net("V3V3"), program, tx, rx, at("cc1", "P")];
        let probe =
            |(i, net): (usize, &NetId)| Probe { name: format!("P{}", i + 1), net: *net, at_mm: (5.0 + i as f64, 8.25), from_below: i != 3 };
        // Under the fifth contact lies a pin of the header, under the seventh a test point.
        let mut l = Layout::default();
        for (part, pad, i) in [("link", 1, 4), ("cc1", 0, 6)] {
            let part = d.part_by_path(part).unwrap();
            let pad = &d.footprint(part).pads[pad];
            let (x_mm, y_mm) = (5.0 + f64::from(i) - pad.x, 8.25 - pad.y);
            l.placements.push(Placement { part, x_mm, y_mm, rot_deg: 0.0, face: Face::Top });
        }
        let name = |part: &str| &d.parts[d.part_by_path(part).unwrap()].refdes;
        let step = |action| TestStep { name: String::new(), action };
        let plan = TestPlan {
            probes: nets.iter().enumerate().map(probe).collect(),
            serial: Some(SerialPort { tx, rx: Some(rx), baud: 115200, pair: false, hex: false, can: None }),
            steps: vec![
                step(TestAction::Power { net: nets[1], volts: 5.0, limit_amps: 0.2 }),
                step(TestAction::MeasureVolts { net: nets[2], min: 3.2, max: 3.4 }),
                step(TestAction::Flash { net: program, clock: None, image: "sentinel.bin".into(), sha256: String::new() }),
            ],
            ..TestPlan::default()
        };
        let c = Coverage::default();
        assert!(!sheet(&d, &l, &plan, &c, &[]).contains("beside the jig"), "nothing depends on that");
        let ask = Ask { what: "warmth beside the jig".into(), what_zh: String::new(), within: 0.08 };
        let around = Around { name: "warmth".into(), unit: Unit::Percent, usual: 0.45, range: Range::new(0.1, 0.9), ask };
        let plan = TestPlan { around: vec![around], ..plan };
        let text = sheet(&d, &l, &plan, &c, &[]);
        assert!(!text.contains("real cable"), "every contact is felt");
        assert!(text.contains("It first asks what there is beside the jig"), "{text}");
        for line in [
            &format!("| P5 | {}, pad 2 | ", name("link")),
            &format!("| P7 | {} | ", name("cc1")),
            "| P1 |  | GND | 5.0 mm, 8.2 mm, from below | minus of the supply, and the ground of everything else |",
            "| P2 |  | VBUS | 6.0 mm, 8.2 mm, from below | plus of the supply, 5V |",
            "| P3 |  | V3V3 | 7.0 mm, 8.2 mm, from below | the meter, when the script asks for it |",
            "from above | the tool that writes the firmware |",
            "from below | RX of the serial adapter |",
            "from below | TX of the serial adapter |",
            "Press the receptacles for P4 into the clamp in the same way",
            "| 7 |",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // Whoever buys the contacts buys the instruments at the same time.
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for thing in [
            "- a power supply that gives 5V and can limit its current to 200mA",
            "- a multimeter",
            "- a USB-serial adapter for signals of 3.3V",
            "- a WCH-LinkE, the programmer that `wlink` works with",
            "- something that measures the warmth beside the jig to within 8 %",
        ] {
            assert!(flat.contains(thing), "{thing}\n{text}");
        }
        assert!(!flat.contains("resistances with less than"), "nobody measures any here: {text}");
        let can = Some(CanLine { fast: 5_000_000, resistor: true });
        let bus = Some(SerialPort { tx, rx: Some(rx), baud: 1_000_000, pair: true, hex: false, can });
        let text = sheet(&d, &l, &TestPlan { serial: bus, ..plan.clone() }, &c, &[]);
        for line in ["| CAN_H of the CAN adapter |", "| CAN_L of the CAN adapter |", "CAN at 1 Mbit/s and CAN FD with data at 5 Mbit/s"] {
            assert!(text.split_whitespace().collect::<Vec<_>>().join(" ").contains(line), "{line}\n{text}");
        }
        // One that is reached from above only needs no bed with contacts, and who only measures
        // resistances needs a meter for that and nothing else.
        let ohms = step(TestAction::MeasureOhms { from: nets[1], to: nets[0], min: 1e3, max: 1e6, after_seconds: 0.0, held: None });
        let above = TestPlan { probes: plan.probes[3..4].to_vec(), steps: vec![ohms], serial: None, ..plan };
        let text = sheet(&d, &l, &above, &c, &[]);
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
        let c = Coverage { reasons: vec![String::new(); faults.len()], faults, harmless: vec![4], ..Coverage::default() };
        let text = sheet(&d, &Layout::default(), &TestPlan::default(), &c, &[]);
        let end = text.split("## Then plug in a real cable").nth(1).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(end.contains("(link): P2 ") && end.contains("(usb.j): CC1, VBUS "), "{end}");
        assert!(end.contains("into every one of them on every finished device") && end.contains("(usb.j) both ways round"), "{end}");
        let only_link = Coverage { harmless: vec![2, 3, 4], ..c };
        assert!(!sheet(&d, &Layout::default(), &TestPlan::default(), &only_link, &[]).contains("both ways"));
    }
}
