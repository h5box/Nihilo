//! Devices to lay out: circuits that make sense, put together from the registry
//! in many sizes and shapes.

use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::fmt::Write;

/// What a device consists of and what its board is like.
#[derive(Clone, Debug)]
pub struct Recipe {
    pub name: &'static str,
    pub supply: Supply,
    pub chips: usize,
    pub sensors: usize,
    pub display: bool,
    pub lights: usize,
    pub buttons: usize,
    pub buzzer: bool,
    /// Headers for a serial link, one per chip at most.
    pub links: usize,
    /// Addressable lights in a row.
    pub chain: usize,
    /// Switched outputs, each with transistor, free-wheeling diode and header.
    pub outputs: usize,
    pub dividers: usize,
    /// Share of the board covered by courtyards, and width over height.
    pub density: f64,
    pub aspect: f64,
    pub corner: f64,
    pub screws: bool,
    /// More lines for the board; `W` and `H` stand for its size.
    pub board: &'static str,
    pub enclosed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Supply {
    Usb,
    /// Five volts from a header, and a regulator.
    Header,
    /// Regulated from outside.
    Bench,
}

impl Default for Recipe {
    fn default() -> Recipe {
        Recipe {
            name: "",
            supply: Supply::Usb,
            chips: 1,
            sensors: 0,
            display: false,
            lights: 1,
            buttons: 0,
            buzzer: false,
            links: 0,
            chain: 0,
            outputs: 0,
            dividers: 0,
            density: 0.3,
            aspect: 1.3,
            corner: 1.0,
            screws: false,
            board: "",
            enclosed: false,
        }
    }
}

const USES: &str = "use mcu/ch32v003\nuse sensor/sht40\nuse display/oled-096\nuse led/indicator\nuse led/ws2812b\n\
    use logic/level-shift\nuse switch/ts1187a\nuse sounder/mlt8530\nuse connector/header\nuse power/usb-c-3v3\n\
    use power/ap2112k\nuse transistor/ao3400a\nuse diode/1n4148w\nuse world/usb-host\nuse world/bench-supply\n";

impl Recipe {
    pub fn source(&self, (w, h): (f64, f64)) -> String {
        let mut s = format!("{USES}\ndevice Board {{\n    net VBUS 5V\n    net V3V3 3.3V\n    net GND ground\n");
        let mut harness = String::new();
        let line = &mut |l: &str| {
            let _ = writeln!(s, "    {l}");
        };
        match self.supply {
            Supply::Usb => {
                line("usb: UsbPower\n    usb.vbus -- VBUS\n    usb.v3v3 -- V3V3\n    usb.gnd -- GND");
                harness += "host: UsbHost\n host.cable -- usb.cable\n";
            }
            Supply::Header => {
                line("pwr: Header4\n    pwr.P1 -- GND\n    pwr.P2 -- GND\n    pwr.P3 -- VBUS\n    pwr.P4 -- VBUS");
                line("ldo: Ap2112k33\n    ldo.VIN -- VBUS\n    ldo.EN -- VBUS\n    ldo.GND -- GND\n    ldo.VOUT -- V3V3");
                harness += "bench: BenchSupply\n bench.P -- VBUS\n bench.N -- GND\n";
            }
            Supply::Bench => {
                line("pwr: Header4\n    pwr.P1 -- GND\n    pwr.P2 -- V3V3\n    pwr.P3 -- VBUS\n    pwr.P4 -- GND");
                harness += "bench: BenchSupply\n bench.P -- V3V3\n bench.N -- GND\n";
                harness += "five: BenchSupply\n five.P -- VBUS\n five.N -- GND\n";
            }
        }
        for i in 0..self.chips {
            line(&format!("mcu{i}: Ch32v003\n    mcu{i}.VDD -- V3V3\n    mcu{i}.VSS -- GND"));
        }
        let chip = |i: usize| i % self.chips.max(1);
        for i in 0..self.sensors {
            line(&format!("env{i}: Sht40\n    env{i}.VDD -- V3V3\n    env{i}.VSS -- GND\n    mcu{0}.i2c(bus{0}) -- env{i}.i2c", chip(i)));
        }
        if self.display {
            line("oled: Oled096\n    oled.VCC -- V3V3\n    oled.GND -- GND\n    mcu0.i2c(bus0) -- oled.i2c");
        }
        for i in 0..self.lights {
            line(&format!("mcu{0}.out(light{i}) -- rl{i}: Res(1k) -- dl{i}: Led(green) -- GND", chip(i)));
        }
        for i in 0..self.buttons {
            line(&format!("mcu{0}.in(button{i}) -- sw{i}: Button -- GND", chip(i)));
        }
        if self.buzzer {
            line("buzzer: Buzzer\n    buzzer.vcc -- V3V3\n    buzzer.gnd -- GND\n    mcu0.pwm(tone) -- buzzer.drive");
        }
        for i in 0..self.links {
            line(&format!("link{i}: Header4\n    link{i}.P1 -- GND\n    link{i}.P4 -- V3V3"));
            line(&format!("mcu{i}.uart(serial{i}).tx -- rtx{i}: Res(470) -- link{i}.P2"));
            line(&format!("mcu{i}.uart(serial{i}).rx -- rrx{i}: Res(470) -- link{i}.P3"));
        }
        for i in 0..self.dividers {
            line(&format!("VBUS -- rt{i}: Res(100k) -- mcu{0}.adc(sense{i}) -- rb{i}: Res(47k) -- GND", chip(i)));
            line(&format!("mcu{0}.adc(sense{i}) -- cs{i}: Cap(100nF) -- GND", chip(i)));
        }
        for i in 0..self.outputs {
            line(&format!("load{i}: Header4\n    load{i}.P1 -- VBUS\n    load{i}.P2 -- VBUS\n    load{i}.P3 -- load{i}.P4"));
            line(&format!("q{i}: Ao3400a\n    q{i}.S -- GND\n    q{i}.D -- load{i}.P4"));
            line(&format!("mcu{0}.out(drive{i}) -- rg{i}: Res(220) -- q{i}.G -- rp{i}: Res(100k) -- GND", chip(i)));
            line(&format!("load{i}.P4 -- df{i}: Diode4148 -- VBUS"));
        }
        if self.chain > 0 {
            line("shift: LevelShift\n    shift.VCC -- VBUS\n    shift.GND -- GND\n    mcu0.out(data) -- shift.A");
            for i in 0..self.chain {
                line(&format!("px{i}: Ws2812b\n    px{i}.VDD -- VBUS\n    px{i}.VSS -- GND"));
                line(&if i == 0 { "shift.Y -- rd: Res(330) -- px0.DIN".to_string() } else { format!("px{}.DOUT -- px{i}.DIN", i - 1) });
            }
        }
        let screws = if self.screws { "screws \"M2.5\" inset 3.5mm" } else { "" };
        let more = self.board.replace("{W}", &w.to_string()).replace("{H}", &h.to_string());
        let _ = writeln!(s, "    board {{\n size {w}mm x {h}mm\n corner {}mm\n {screws}\n {more}\n }}", self.corner);
        if self.enclosed {
            s.push_str("    enclosure { wall 2mm }\n");
        }
        let _ = writeln!(s, "    harness {{\n {harness} }}\n}}");
        s
    }

    /// Compiled, with a board of the size that gives the wanted density.
    pub fn design(&self) -> Design {
        const ROOMY: (f64, f64) = (300.0, 300.0);
        let mut plain = self.clone();
        plain.board = "";
        let area = covered(&design_of(&plain.source(ROOMY))) / self.density;
        let height = (area / self.aspect).sqrt();
        let round = |v: f64| (v * 2.0).ceil() / 2.0;
        design_of(&self.source((round(height * self.aspect), round(height))))
    }
}

/// Square millimetres of the courtyards of a design.
pub fn covered(d: &Design) -> f64 {
    d.real_parts().map(|(p, _)| d.footprint(p).courtyard).map(|c| c.width() * c.height()).sum()
}

pub fn design_of(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.to_string());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}\n{source}", c.diags.render(&c.sources)))
}

/// Two sockets in a case, a header and a button beside them, with these lines in its board
/// block.
pub fn two_sockets(board: &str) -> Design {
    design_of(&format!(
        "use connector/usb-c, connector/header, switch/ts1187a, sensor/sht40, led/indicator
        device Two {{
            net VBUS 5V
            net V3 3.3V
            net GND ground
            a: UsbC
            b: UsbC
            a.VBUS -- VBUS
            b.VBUS -- VBUS
            a.GND -- GND
            b.GND -- GND
            link: Header4
            link.P1 -- GND
            link.P2 -- V3
            t: Sht40
            t.VDD -- V3
            t.VSS -- GND
            V3 -- ra: Res(10k) -- t.SDA -- link.P3
            V3 -- rb: Res(10k) -- t.SCL -- link.P4
            V3 -- r: Res(1k) -- l: Led(green) -- sw: Button -- GND
            board {{ corner 2mm; screws \"M2.5\" inset 3.5mm; {board} }}
            enclosure {{ color \"#f0f0f0\" }}
        }}"
    ))
}

/// Half bridges for a motor, each with its shunt and a filter in front of the chip that
/// measures its current, their gates driven from outside, on a board with these lines in its block. The registry has no shunt yet, so resistors of its
/// size stand in for them and get their value here.
pub fn power_stage(legs: usize, board: &str) -> Design {
    let mut s = String::from(
        "use passive, connector/header, transistor/ao3400a, mcu/ch32v003, sensor/sht40, power/ap2112k
        // Of the size that is usual for 3.2 mm x 2.5 mm.
        part Quartz {
            class crystal
            brief \"Crystal\"
            pin 1 A passive
            pin 3 B passive
            pin 2 4 CASE ground
            footprint \"3225\" {
                pad 1 rect 1.4mm x 1.2mm at -1.1mm -0.85mm
                pad 2 rect 1.4mm x 1.2mm at 1.1mm -0.85mm
                pad 3 rect 1.4mm x 1.2mm at 1.1mm 0.85mm
                pad 4 rect 1.4mm x 1.2mm at -1.1mm 0.85mm
            }
            body 3.2mm x 2.5mm x 0.8mm color \"#c0c0c0\"
        }
        device Stage {
            net VM 12V
            net GND ground
            feed: Header4
            feed.P1 -- VM
            feed.P2 -- VM
            feed.P3 -- GND
            feed.P4 -- GND
            motor: Header4
            net V3 3.3V
            net V5 5V
            logic: Header4
            logic.P1 -- V5
            logic.P3 -- GND
            reg: Ap2112k33
            reg.VIN -- V5
            reg.EN -- V5
            reg.VOUT -- V3
            reg.GND -- GND
            mcu: Ch32v003
            mcu.VDD -- V3
            mcu.VSS -- GND
            clock: Quartz
            clock.CASE -- GND
            clock.A -- mcu.PA1
            clock.B -- mcu.PA2
            clock.A -- ca: Cap(100pF) -- GND
            clock.B -- cb: Cap(100pF) -- GND
            air: Sht40
            air.VDD -- V3
            air.VSS -- GND
            mcu.i2c(bus) -- air.i2c\n",
    );
    for i in 0..legs {
        let _ = writeln!(
            s,
            "VM -- c{i}: Cap(1uF, 50V) -- GND
            qh{i}: Ao3400a
            ql{i}: Ao3400a
            qh{i}.D -- VM
            qh{i}.S -- ql{i}.D -- motor.P{}
            ql{i}.S -- rs{i}: PowerRes(0.56) -- GND
            ql{i}.S -- rf{i}: Res(1k) -- mcu.adc(amps{i}) -- cf{i}: Cap(1nF) -- GND
            gates{i}: Header4
            gates{i}.P1 -- gh{i}: Res(22) -- qh{i}.G
            gates{i}.P2 -- gl{i}: Res(22) -- ql{i}.G
            gates{i}.P3 -- ql{i}.S
            gates{i}.P4 -- GND",
            i + 1
        );
    }
    let mut d = design_of(&format!("{s} board {{ {board} }} }}"));
    for i in 0..legs {
        let shunt = d.part_by_path(&format!("rs{i}")).unwrap();
        d.parts[shunt].elements[0].params.insert("ohms".into(), 0.01);
    }
    d
}

/// A socket for USB and a plug for 24 V, each with the part that takes a spark into it, a
/// controller and what fills the board between them.
pub fn sparks(board: &str) -> Design {
    let mut s = String::from(
        "use passive, connector/usb-c, connector/screw-terminal, diode/usblc6-2sc6, diode/tvs
        use power/ht75xx, mcu/stm32, switch/ts1187a, led/indicator
        device Sparks {
            net VM 24V amps 1A
            net VBUS 5V
            net V3 3.3V
            net GND ground
            feed: Screw2
            feed.P1 -- VM
            feed.P2 -- GND
            VM -- tvs: Tvs(26V) -- GND
            VM -- cin: Cap(1uF, 50V) -- GND
            logic: Ht7533
            logic.VIN -- VM
            logic.VOUT -- V3
            logic.GND -- GND
            V3 -- cout: Cap(10uF, 10V) -- GND
            usb: UsbC5V
            usb.VBUS -- VBUS
            usb.GND -- GND
            usb.SHELL -- GND
            usb.CC1 -- rcc1: Res(5.1k) -- GND
            usb.CC2 -- rcc2: Res(5.1k) -- GND
            VBUS -- rv: Res(2.2k) -- GND
            clamp: Usblc6
            clamp.GND -- GND
            clamp.IO1 -- usb.DP1
            clamp.IO1 -- usb.DP2
            clamp.IO2 -- usb.DN1
            clamp.IO2 -- usb.DN2
            mcu: Stm32g431cb
            mcu.VBAT -- V3
            mcu.VDDA -- V3
            mcu.VREF -- V3
            mcu.VDD_24 -- V3
            mcu.VDD_36 -- V3
            mcu.VDD_48 -- V3
            mcu.VSSA -- GND
            mcu.VSS_23 -- GND
            mcu.VSS_35 -- GND
            mcu.VSS_47 -- GND
            mcu.usbfs(host).dp -- rdp: Res(47ohm) -- clamp.IO1
            mcu.usbfs(host).dm -- rdm: Res(47ohm) -- clamp.IO2\n",
    );
    for i in 0..4 {
        let _ = writeln!(s, "V3 -- cv{i}: Cap(100nF) -- GND");
        let _ = writeln!(s, "mcu.in(key{i}) -- key{i}: Button -- GND");
        let _ = writeln!(s, "mcu.out(lamp{i}) -- rl{i}: Res(1k) -- lamp{i}: Led(green) -- GND");
    }
    design_of(&format!("{s} board {{ {board} }} }}"))
}

/// The device put together from the examples of the guide.
pub fn guide() -> Design {
    const GUIDE: &str = include_str!("../../../../docs/LANGUAGE.md");
    let example = |mark: &str| {
        let mut blocks = GUIDE.split("\n```").skip(1).step_by(2).filter_map(|b| b.split_once('\n'));
        blocks.find(|(_, b)| b.contains(mark)).unwrap_or_else(|| panic!("no example with {mark:?}")).1
    };
    let device = example("device Sentinel {").trim_end().strip_suffix('}').unwrap();
    // What the guide says about scenarios needs parts that this device has not; the limits name one of them.
    let parts = [device, example("board {"), example("enclosure {"), example("harness {"), "}\nscenario too-hot for 4s { }"];
    design_of(&parts.join("\n"))
}

pub fn sentinel() -> Design {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
    let project = Project::load(std::path::Path::new(dir)).unwrap();
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// What `nihilo init` starts with.
pub fn blank() -> Design {
    design_of(&include_str!("../../../nihilo/templates/blank/hw/main.nhl").replace("{{Name}}", "Blank"))
}

pub fn recipes() -> Vec<Recipe> {
    let r = Recipe::default;
    vec![
        Recipe { name: "blinker", ..r() },
        Recipe { name: "blinker-crowded", density: 0.6, ..r() },
        Recipe { name: "blinker-sparse", density: 0.12, ..r() },
        Recipe { name: "thermometer", sensors: 1, links: 1, ..r() },
        Recipe { name: "thermometer-crowded", sensors: 1, links: 1, density: 0.55, ..r() },
        Recipe { name: "thermometer-case", sensors: 1, links: 1, screws: true, corner: 3.0, enclosed: true, density: 0.22, ..r() },
        Recipe { name: "panel", lights: 6, buttons: 6, density: 0.4, aspect: 1.8, ..r() },
        Recipe { name: "panel-crowded", lights: 8, buttons: 4, density: 0.6, aspect: 1.5, ..r() },
        Recipe { name: "alarm", sensors: 1, buzzer: true, buttons: 1, lights: 2, density: 0.45, ..r() },
        Recipe { name: "alarm-crowded", sensors: 1, buzzer: true, buttons: 1, lights: 2, density: 0.6, ..r() },
        Recipe { name: "alarm-case", sensors: 1, buzzer: true, buttons: 1, screws: true, corner: 3.0, enclosed: true, density: 0.3, ..r() },
        Recipe { name: "clock", display: true, buttons: 2, density: 0.25, screws: true, corner: 2.0, aspect: 1.2, ..r() },
        Recipe {
            name: "clock-case",
            display: true,
            sensors: 1,
            buttons: 2,
            density: 0.25,
            screws: true,
            corner: 3.0,
            enclosed: true,
            ..r()
        },
        Recipe { name: "strip-8", chain: 8, density: 0.35, aspect: 6.0, ..r() },
        Recipe { name: "strip-16", chain: 16, density: 0.3, aspect: 9.0, supply: Supply::Bench, ..r() },
        Recipe { name: "matrix-16", chain: 16, density: 0.45, aspect: 1.2, ..r() },
        Recipe { name: "matrix-30", chain: 30, density: 0.4, aspect: 1.4, supply: Supply::Header, ..r() },
        Recipe { name: "relay", outputs: 3, density: 0.4, supply: Supply::Header, ..r() },
        Recipe { name: "relay-crowded", outputs: 4, density: 0.58, supply: Supply::Header, lights: 2, ..r() },
        Recipe { name: "two-chips", chips: 2, links: 2, lights: 2, density: 0.35, ..r() },
        Recipe { name: "two-chips-crowded", chips: 2, links: 2, sensors: 2, lights: 4, buttons: 2, density: 0.55, ..r() },
        Recipe { name: "two-chips-bench", chips: 2, sensors: 2, dividers: 4, supply: Supply::Bench, density: 0.4, ..r() },
        Recipe { name: "logger", dividers: 5, links: 1, density: 0.45, ..r() },
        Recipe { name: "logger-stick", dividers: 3, links: 1, density: 0.4, aspect: 4.0, ..r() },
        Recipe { name: "stick-long", sensors: 1, links: 1, lights: 3, density: 0.3, aspect: 7.0, ..r() },
        Recipe { name: "tall", sensors: 1, buttons: 2, links: 1, density: 0.4, aspect: 0.3, ..r() },
        Recipe { name: "bare", supply: Supply::Bench, density: 0.5, ..r() },
        Recipe { name: "all", sensors: 1, buzzer: true, buttons: 2, links: 1, lights: 3, dividers: 2, outputs: 1, density: 0.4, ..r() },
        Recipe {
            name: "all-crowded",
            sensors: 1,
            buzzer: true,
            buttons: 2,
            links: 1,
            lights: 3,
            dividers: 2,
            outputs: 1,
            density: 0.6,
            ..r()
        },
        Recipe {
            name: "all-case",
            sensors: 1,
            buzzer: true,
            buttons: 2,
            links: 1,
            lights: 3,
            dividers: 2,
            density: 0.3,
            screws: true,
            corner: 3.0,
            enclosed: true,
            board: "place usb.j edge left at 15mm\n place link0 edge right\n place env0 away usb.ldo 12mm\n text \"TX\" near link0.P2\n text \"RX\" near link0.P3",
            ..r()
        },
        Recipe {
            name: "below",
            sensors: 1,
            links: 1,
            lights: 2,
            density: 0.6,
            board: "place rl0 bottom\n place rl1 bottom\n place rtx0 bottom\n place rrx0 bottom\n place mcu0 bottom",
            ..r()
        },
        Recipe {
            name: "below-chain",
            chain: 9,
            density: 0.6,
            aspect: 1.1,
            board: "place mcu0 bottom\n place shift bottom\n place rd bottom\n place rl0 bottom",
            ..r()
        },
        Recipe {
            name: "fixed-row",
            chain: 6,
            density: 0.3,
            aspect: 3.0,
            board: "place px0 at 8mm 10mm\n place px1 at 18mm 10mm\n place px2 at 28mm 10mm\n place px3 at 38mm 10mm\n place px4 at 48mm 10mm\n place px5 at 58mm 10mm",
            ..r()
        },
        Recipe {
            name: "fixed-mixture",
            sensors: 1,
            buttons: 3,
            lights: 3,
            density: 0.3,
            screws: true,
            corner: 2.0,
            board: "place sw0 at 11mm 8mm\n place sw1 at 20.5mm 8mm\n place sw2 at 30mm 8mm\n place usb.j edge top\n place mcu0 at 25mm 20mm rot 45deg\n text \"A\" at 11mm 13mm\n text \"B\" at 20.5mm 13mm\n text \"C\" at 30mm 13mm",
            ..r()
        },
        Recipe {
            name: "headers-at-edges",
            links: 1,
            outputs: 2,
            density: 0.4,
            board: "place link0 edge left\n place load0 edge right\n place load1 edge right\n place usb.j edge bottom",
            ..r()
        },
        Recipe { name: "loads", outputs: 6, density: 0.45, supply: Supply::Bench, aspect: 2.2, ..r() },
        Recipe { name: "sensor-pair", chips: 2, sensors: 2, buzzer: true, display: true, density: 0.22, screws: true, corner: 2.0, ..r() },
    ]
}
