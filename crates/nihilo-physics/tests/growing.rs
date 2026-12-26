//! Heat that grows with the temperature of what makes it.

mod support;

use nihilo_ir::{Copper, Design, Layout, PartStress, Pour, SimReport};
use nihilo_physics::{Growing, Heats, growing, heat, heat_with, watts};
use support::*;

/// Two transistors that switch 12 V, one of them at the supply, a follower and a coil.
fn stage() -> (Design, Layout) {
    let d = design(
        "use transistor/ao3400a\nuse transistor/ao3401a\n
         part Coil { class inductor; pin 1 A passive; pin 2 B passive; model { inductor l A B henries 10uH dcr 50mohm }
            rating { theta-ja 60C/W }
            footprint \"L\" { pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }
            body 3mm x 2mm x 1mm color \"#202020\" }
         device T { net V 12V; net GND ground; net G; net H; net X; net Y; net Z
            low: Ao3400a; low.D -- X; low.G -- G; low.S -- GND
            high: Ao3401a; high.D -- Y; high.G -- H; high.S -- V
            follower: Ao3400a; follower.D -- V; follower.G -- G; follower.S -- Z
            coil: Coil; coil.A -- V; coil.B -- X
            board { size 60mm x 40mm } }",
    );
    let mut l = Layout::default();
    put(&d, &mut l, &[("low", 10.0, 10.0, 0.0), ("high", 50.0, 10.0, 0.0), ("follower", 10.0, 30.0, 0.0), ("coil", 50.0, 30.0, 0.0)]);
    l.pours.push(Pour { net: net(&d, "X"), layer: Copper::TOP, polygons: vec![rectangle(10.7, 2.0, 16.0, 16.0)] });
    (d, l)
}

/// A run with 2 A through `part`, its gate driven from 0 to 10 V.
fn run(d: &Design, part_name: &str, heat: f64) -> SimReport {
    let mut r = quiet_run(d, 1.0);
    let n = &mut r.nodes[0];
    for (name, low, high) in [("V", 12.0, 12.0), ("G", 0.0, 10.0), ("H", 2.0, 12.0), ("Z", 0.0, 8.0)] {
        (n.nets[net(d, name)].min_volts, n.nets[net(d, name)].max_volts) = (low, high);
    }
    n.parts[part(d, part_name)] = PartStress { avg_amps: 2.0, peak_amps: 2.0, avg_watts: heat, ..PartStress::default() };
    r
}

/// AO3400A, revision 3.1: 28 mohm at 125 C where it has 18 at 25 C.
#[test]
fn a_transistor_warms_itself() {
    let (d, l) = stage();
    let p = part(&d, "low");
    let conducting = 4.0 * 4.0 * 18e-3;
    for part_heat in [conducting, conducting / 4.0] {
        let mut watts = vec![0.0; d.parts.len()];
        watts[p] = part_heat;
        let mut grows = vec![Growing::default(); d.parts.len()];
        grows[p].channel = part_heat;
        let cold = heat_with(&d, &l, &Heats { watts: &watts, ..Heats::default() }, 40.0);
        let warm = heat_with(&d, &l, &Heats { watts: &watts, growing: &grows, ..Heats::default() }, 40.0);
        let of = |r: &nihilo_ir::ThermalReport| *r.parts.iter().find(|x| x.part == p).unwrap();
        let (cold, warm) = (of(&cold), of(&warm));
        // Between the two temperatures of the datasheet as a power of the absolute one.
        let power = f64::ln(28.0 / 18.0) / f64::ln(398.15 / 298.15);
        let theirs = part_heat * ((warm.junction_c + 273.15) / 298.15).powf(power);
        println!(
            "{part_heat:.3} W: {:.1} C, with its growth {:.1} C and {:.3} W, by the datasheet {theirs:.3}",
            cold.junction_c, warm.junction_c, warm.watts
        );
        assert!((warm.watts / theirs - 1.0).abs() < 0.02 && warm.junction_c > cold.junction_c);
        // The same as if somebody had known the heat before.
        watts[p] = warm.watts;
        let again = of(&heat(&d, &l, &watts, 40.0));
        assert!((again.junction_c - warm.junction_c).abs() < 0.01 * (warm.junction_c - 40.0));
    }
}

/// Heat that grows faster than the board carries it away stops growing where copper melts, so
/// that there is an answer: far too hot.
#[test]
fn running_away() {
    let (d, l) = stage();
    let p = part(&d, "low");
    let mut watts = vec![0.0; d.parts.len()];
    watts[p] = 6.0;
    let mut grows = vec![Growing::default(); d.parts.len()];
    grows[p].channel = 6.0;
    let r = heat_with(&d, &l, &Heats { watts: &watts, growing: &grows, ..Heats::default() }, 40.0);
    let t = r.parts.iter().find(|x| x.part == p).unwrap().junction_c;
    println!("{t:.0} C");
    assert!(t.is_finite() && t > 1083.0);
}

#[test]
fn what_grows() {
    let (d, _) = stage();
    let of = |name: &str, heat: f64| growing(&d, &[run(&d, name, heat)], false)[part(&d, name)];
    // 18 mohm at 10 V and 4 A2; the rest is made at the edges.
    let low = of("low", 0.5);
    println!("{low:?} {:?} {:?} {:?}", of("high", 0.5), of("follower", 8.0), of("coil", 0.2));
    assert!((low.channel / (4.0 * 18e-3) - 1.0).abs() < 0.05 && low.wire == 0.0);
    // Never more than there is.
    assert_eq!(of("low", 0.01).channel, 0.01);
    // AO3401A, revision 3: 41 mohm at -10 V.
    assert!((of("high", 0.5).channel / (4.0 * 41e-3) - 1.0).abs() < 0.1);
    assert_eq!(of("coil", 0.2), Growing { wire: 0.2, channel: 0.0 });
    // 2 V at its gate leave 4 V and more at the transistor: that heat is no matter of its channel.
    assert!(of("follower", 8.0).channel < 0.5);
    assert_eq!(watts(&d, &[run(&d, "low", 0.5)])[part(&d, "low")], 0.5);
}

/// A relay: its coil of 225 ohm at 12 V, by hand 0.64 W, is copper. What its contacts make of the current of a motor
/// stays, or a loop that is not there heats it until copper melts.
#[test]
fn contacts_are_no_copper_wire() {
    let d = design(
        "use relay/grk\n
         device T { net V 12V; net GND ground; net A; net B
            k: Grk112; k.COIL1 -- V; k.COIL2 -- GND; k.COM -- A; k.NC -- B
            board { size 60mm x 40mm } }",
    );
    let k = part(&d, "k");
    let of = |amps: f64, heat: f64, lasting: bool| {
        let mut r = quiet_run(&d, 2.0);
        let s = PartStress { avg_amps: amps, peak_amps: 12.0 / 225.0, avg_watts: heat, ..PartStress::default() };
        r.nodes[0].parts[k] = PartStress { second_amps: 12.0 / 225.0, second_watts: heat + 0.1, ..s };
        growing(&d, &[r], lasting)[k]
    };
    let coil = 12.0 * 12.0 / 225.0;
    let grows = of(12.0 / 225.0, coil + 9.4, false);
    assert!((grows.wire / coil - 1.0).abs() < 1e-9 && grows.channel == 0.0, "{grows:?}");
    // For half of the time, and in the worst second all of it.
    assert!((of(6.0 / 225.0, 5.0, false).wire / coil - 0.5).abs() < 1e-9);
    assert!((of(6.0 / 225.0, 5.0, true).wire / coil - 1.0).abs() < 1e-9);
    // Without a current in the coil, and never more than there is.
    assert_eq!(of(0.0, 12.5, false), Growing::default());
    assert_eq!(of(12.0 / 225.0, 0.2, false).wire, 0.2);
}

/// A bridge in one chip: DRV8871, whose data sheet draws in figure 1 1.55 times the resistance at 125 C. A regulator
/// carries as much, but its heat is that of volts that it takes away.
#[test]
fn a_chip_with_its_own_transistors() {
    let d = design(
        "use motor-driver/h-bridge\nuse power/ap2112k\nuse passive\n
         device T { net V 12V; net GND ground; net A; net B; net LOW 3.3V
            bridge: Drv8871; bridge.VM -- V; bridge.GND -- GND; bridge.PGND -- GND; bridge.PAD -- GND
            bridge.OUT1 -- A; bridge.OUT2 -- B; bridge.IN1 -- V; bridge.IN2 -- GND; bridge.ILIM -- r: Res(47k) -- GND
            ldo: Ap2112k33; ldo.VIN -- V; ldo.EN -- V; ldo.GND -- GND; ldo.VOUT -- LOW
            board { size 60mm x 40mm } }",
    );
    let of = |name: &str, heat: f64| {
        let mut r = quiet_run(&d, 1.0);
        r.nodes[0].parts[part(&d, name)] = PartStress { avg_amps: 0.6, peak_amps: 1.2, avg_watts: heat, ..PartStress::default() };
        growing(&d, &[r], false)[part(&d, name)]
    };
    // Its supply carries the current of the motor for half of the time, its transistors all the time.
    assert_eq!(of("bridge", 1.44 * 0.565), Growing { channel: 1.44 * 0.565, wire: 0.0 });
    assert_eq!(of("ldo", 0.5), Growing::default());

    let mut l = Layout::default();
    put(&d, &mut l, &[("bridge", 30.0, 20.0, 0.0)]);
    l.pours.push(Pour { net: net(&d, "GND"), layer: Copper::TOP, polygons: vec![rectangle(5.0, 5.0, 50.0, 30.0)] });
    let p = part(&d, "bridge");
    let mut watts = vec![0.0; d.parts.len()];
    watts[p] = 1.44 * 0.565;
    let mut grows = vec![Growing::default(); d.parts.len()];
    grows[p] = of("bridge", watts[p]);
    let r = heat_with(&d, &l, &Heats { watts: &watts, growing: &grows, ..Heats::default() }, 40.0);
    let warm = r.parts.iter().find(|x| x.part == p).unwrap();
    // As a power of the absolute temperature between the two of the figure.
    let theirs = ((warm.junction_c + 273.15) / 298.15).powf(f64::ln(1.55) / f64::ln(398.15 / 298.15));
    println!("{:.1} C, {:.3} times, by the data sheet {theirs:.3}", warm.junction_c, warm.watts / watts[p]);
    assert!((warm.watts / watts[p] / theirs - 1.0).abs() < 0.02);
}
