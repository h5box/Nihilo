//! Devices put together at random from the parts of the registry.

use super::layout::Dice;
use nihilo_ir::Design;
use nihilo_lang::{Project, compile};
use std::fmt::Write;
use std::path::Path;

/// The device that everything is tried on.
pub fn sentinel() -> Design {
    example("sentinel")
}

pub fn example(name: &str) -> Design {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
    let project = Project::load(&dir).expect("the example is a project");
    compile(&project).design.expect("the example compiles")
}

pub fn design(source: &str) -> Design {
    let mut project = Project::detached();
    project.manifest.device.name = "board".into();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let compiled = compile(&project);
    assert!(!compiled.diags.has_errors(), "{}\n{source}", compiled.diags.render(&compiled.sources));
    compiled.design.expect("no errors")
}

const RESISTORS: [&str; 7] = ["330", "470", "1k", "2.2k", "10k", "47k", "100k"];
const CAPACITORS: [&str; 5] = ["100nF", "1uF", "2.2uF", "4.7uF", "10uF"];

/// The source of a device; the same seed gives the same one.
pub fn source(seed: u64) -> String {
    let mut dice = Dice::new(seed);
    let mut body = String::new();
    let mut uses = vec!["passive", "led/indicator", "connector/header", "switch/ts1187a"];
    let usb = dice.roll(3);
    let line = |body: &mut String, text: String| {
        let _ = writeln!(body, "    {text}");
    };
    body += "    net V3V3 3.3V\n    net GND ground\n";
    match usb {
        0 => {
            uses.push("power/usb-c-3v3");
            body += "    net VBUS 5V\n    usb: UsbPower\n    usb.vbus -- VBUS\n    usb.v3v3 -- V3V3\n    usb.gnd -- GND\n";
        }
        1 => {
            uses.extend(["connector/usb-c", "power/ap2112k"]);
            body += "    net VBUS 5V\n    j: UsbC\n    j.VBUS -- VBUS\n    j.GND -- GND\n    j.SHELL -- GND\n    j.CC1 -- rc1: Res(5.1k) -- GND\n    \
                     j.CC2 -- rc2: Res(5.1k) -- GND\n    ldo: Ap2112k33\n    ldo.VIN -- VBUS\n    ldo.EN -- VBUS\n    ldo.GND -- GND\n    ldo.VOUT -- V3V3\n";
        }
        // Fed from outside.
        _ => body += "    feed: Header4\n    feed.P1 -- V3V3\n    feed.P2 -- GND\n",
    }
    let mcu = dice.roll(5) > 0;
    if mcu {
        uses.push("mcu/ch32v003");
        body += "    mcu: Ch32v003\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND\n";
        if dice.roll(2) == 0 {
            uses.push("sensor/sht40");
            body += "    env: Sht40\n    env.VDD -- V3V3\n    env.VSS -- GND\n    mcu.i2c(bus) -- env.i2c\n";
            if dice.roll(2) == 0 {
                uses.push("display/oled-096");
                body += "    oled: Oled096\n    oled.VCC -- V3V3\n    oled.GND -- GND\n    mcu.i2c(bus) -- oled.i2c\n";
            }
        }
        if dice.roll(3) == 0 {
            uses.push("sounder/mlt8530");
            body += "    buzzer: Buzzer\n    buzzer.vcc -- V3V3\n    buzzer.gnd -- GND\n    mcu.pwm(tone) -- buzzer.drive\n";
        }
        if dice.roll(3) == 0 {
            uses.push("led/ws2812b");
            body += "    rgb: Ws2812b\n    rgb.VDD -- V3V3\n    rgb.VSS -- GND\n    mcu.out(pixel) -- rgb.DIN\n";
        }
        for k in 0..dice.roll(3) {
            line(&mut body, format!("mcu.in(key{k}) -- sw{k}: Button -- GND"));
        }
        for k in 0..1 + dice.roll(2) {
            let (r, color) = (*dice.pick(&RESISTORS[..4]), *dice.pick(&["green", "red"]));
            line(&mut body, format!("mcu.out(lamp{k}) -- rl{k}: Res({r}) -- dl{k}: Led({color}) -- GND"));
        }
        if dice.roll(2) == 0 {
            body += "    link: Header4\n    link.P1 -- GND\n    link.P4 -- V3V3\n    mcu.uart(serial).tx -- rtx: Res(470) -- link.P2\n    \
                     mcu.uart(serial).rx -- rrx: Res(470) -- link.P3\n";
        }
    } else {
        for k in 0..1 + dice.roll(3) {
            line(
                &mut body,
                format!("V3V3 -- rl{k}: Res({}) -- dl{k}: Led({}) -- GND", dice.pick(&RESISTORS), dice.pick(&["green", "red"])),
            );
        }
    }
    for k in 0..dice.roll(4) {
        line(&mut body, format!("V3V3 -- cx{k}: Cap({}) -- GND", dice.pick(&CAPACITORS)));
    }
    for k in 0..dice.roll(3) {
        let (a, b) = (*dice.pick(&RESISTORS), *dice.pick(&RESISTORS));
        line(&mut body, format!("net MID{k}"));
        line(&mut body, format!("V3V3 -- rt{k}: Res({a}) -- MID{k} -- rb{k}: Res({b}) -- GND"));
        line(&mut body, format!("MID{k} -- cm{k}: Cap({}) -- GND", dice.pick(&CAPACITORS)));
        if mcu {
            line(&mut body, format!("mcu.adc(level{k}) -- MID{k}"));
        }
    }
    if dice.roll(4) == 0 {
        uses.extend(["transistor/ao3400a", "transistor/ao3401a", "diode/1n4148w"]);
        let r = *dice.pick(&RESISTORS);
        body += "    qn: Ao3400a\n    qp: Ao3401a\n    qp.S -- V3V3\n    qn.S -- GND\n";
        line(&mut body, format!("V3V3 -- rg1: Res({r}) -- qp.G"));
        body += "    qp.G -- qn.D\n    qp.D -- rg2: Res(1k) -- qn.G\n    qn.G -- dg: Diode4148 -- V3V3\n";
    }
    uses.sort_unstable();
    uses.dedup();
    let uses: String = uses.iter().map(|u| format!("use {u}\n")).collect();
    format!("{uses}\ndevice Board {{\n{body}    board {{ size 60mm x 50mm }}\n}}\n")
}
