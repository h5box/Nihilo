//! Winding and housing of a motor against a datasheet and ngspice.

use nihilo_physics::motor::{Load, Motor, Warm, three_phase_watts};
use std::process::Command;

/// maxon EC 45 flat, 50 W, as its catalogue has it, lines 17 to 20.
const FLAT: Motor = Motor { winding_k_w: 4.95, housing_k_w: 4.13, winding_s: 18.4, housing_s: 207.0 };

const COLD: Warm = Warm { winding_c: 25.0, housing_c: 25.0 };

/// The catalogue: with the nominal current at the nominal speed and 25 C around it the winding
/// gets to 125 C. Losses without a load are measured at the speed without a load; here they fall in
/// proportion to the speed. The two fast windings agree. The slow ones get
/// hotter than the four numbers say, as if this rotor on the outside cooled less where it turns
/// slowly: the catalogue does not say, and docs/PHYSICS.md warns of it.
#[test]
fn nominal_current_of_a_catalogue() {
    // Volts, rpm and amperes without a load, nominal rpm and amperes, ohms between terminals.
    let windings = [
        (18.0, 6720.0, 0.247, 5220.0, 3.46, 0.463, 0.95..1.0),
        (24.0, 6710.0, 0.185, 5250.0, 2.32, 1.03, 0.95..1.0),
        (24.0, 4730.0, 0.106, 3480.0, 1.41, 2.82, 0.8..0.85),
        (36.0, 3360.0, 0.0423, 2360.0, 0.828, 7.46, 0.65..0.7),
    ];
    for (volts, free_rpm, free_amps, rpm, amps, ohms, wanted) in windings {
        // The catalogue counts direct current through two of the three wires.
        let copper_watts = amps * amps * ohms / (1.0 + 3.93e-3 * 5.0);
        let other_watts = volts * free_amps * rpm / free_rpm;
        let r = FLAT.rest(&Load { copper_watts, other_watts, air_c: 25.0 }).unwrap();
        // Iron is wound around: its heat passes from there like that of the winding.
        let inner = other_watts * FLAT.winding_k_w;
        let share = (r.winding_c + inner - 25.0) / 100.0;
        println!("{amps} A: {:.0} C, housing {:.0} C, {share:.2} of the rise in the catalogue", r.winding_c + inner, r.housing_c);
        assert!(wanted.contains(&share), "{amps} A: {share}");
    }
}

/// Copper heats the same whether a direct current passes two windings of a star or alternating
/// ones all three with the same product of current and field: 3 x (I / sqrt 2)^2 R / 2 for a
/// peak of I.
#[test]
fn three_phases() {
    let peak = 10.0f64;
    let watts = three_phase_watts(peak / 2f64.sqrt(), 0.2, 20.0);
    assert!((watts - 3.0 * peak * peak / 2.0 * 0.1).abs() < 1e-9);
    assert!((three_phase_watts(1.0, 1.0, 25.0) * (1.0 + 3.93e-3 * 5.0) - 1.5).abs() < 1e-12);
}

/// Volts are kelvin above the air, amperes are watts, farads are joules per kelvin.
fn spice(m: &Motor, l: &Load, from: Warm, at: &[f64]) -> Vec<Warm> {
    let longest = at.iter().copied().fold(0.0, f64::max);
    let mut deck = format!(
        "* motor\nBw 0 w I={}*(1+3.93e-3*(V(w)+{}))\nIh 0 h {}\nRw w h {}\nRh h 0 {}\nCw w 0 {} IC={}\nCh h 0 {} IC={}\n.tran {} {longest} 0 {} uic\n",
        l.copper_watts,
        l.air_c - 20.0,
        l.other_watts,
        m.winding_k_w,
        m.housing_k_w,
        m.winding_s / m.winding_k_w,
        from.winding_c - l.air_c,
        m.housing_s / m.housing_k_w,
        from.housing_c - l.air_c,
        longest / 100.0,
        longest / 4000.0,
    );
    for (i, t) in at.iter().enumerate() {
        deck += &format!(".meas tran w{i} FIND V(w) AT={t}\n.meas tran h{i} FIND V(h) AT={t}\n");
    }
    deck += ".end\n";
    let dir = std::env::temp_dir().join(format!("nihilo-motor-{}-{}", std::process::id(), l.copper_watts as u32));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("motor.cir"), deck).unwrap();
    let out = Command::new("sh").args(["-c", "ulimit -t 60 && exec ngspice -b motor.cir"]).current_dir(&dir).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let read = |name: String| -> f64 {
        let line = text.lines().find(|l| l.split_whitespace().next() == Some(&name)).unwrap_or_else(|| panic!("{name}: {text}"));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    (0..at.len()).map(|i| Warm { winding_c: l.air_c + read(format!("w{i}")), housing_c: l.air_c + read(format!("h{i}")) }).collect()
}

/// At its nominal load, cooling down, and standing still with 15 A, where the winding runs away.
#[test]
fn seconds_against_ngspice() {
    if Command::new("ngspice").arg("--version").output().is_err() {
        println!("ngspice is missing: nothing compared");
        return;
    }
    let hot = Warm { winding_c: 120.0, housing_c: 60.0 };
    let stall = 15.0 * 15.0 * 0.463;
    for (copper_watts, other_watts, from, at) in [
        (5.5, 3.4, COLD, [2.0, 20.0, 200.0, 900.0]),
        (0.0, 0.0, hot, [2.0, 20.0, 200.0, 900.0]),
        (stall, 0.0, COLD, [0.5, 2.0, 4.0, 8.0]),
        (stall, 0.0, hot, [0.5, 2.0, 4.0, 8.0]),
    ] {
        let l = Load { copper_watts, other_watts, air_c: 25.0 };
        for (t, theirs) in at.iter().zip(spice(&FLAT, &l, from, &at)) {
            let ours = FLAT.after(&l, from, *t);
            println!("{copper_watts:.1} W, {t} s: {ours:.2?} instead of {theirs:.2?}");
            for (a, b) in [(ours.winding_c, theirs.winding_c), (ours.housing_c, theirs.housing_c)] {
                assert!((a - b).abs() < 0.05 + 1e-3 * (b - 25.0).abs(), "{ours:?} {theirs:?}");
            }
        }
    }
}

/// The limits agree with each other: what it lasts, what it gets to for good, and that it runs away.
#[test]
fn limits() {
    let air_c = 25.0;
    let good = FLAT.copper_for_good(3.0, air_c, 125.0);
    let l = Load { copper_watts: good, other_watts: 3.0, air_c };
    let rest = FLAT.rest(&l).unwrap();
    assert!((rest.winding_c - 125.0).abs() < 1e-9);
    let late = FLAT.after(&l, COLD, 1e5);
    assert!((late.winding_c - rest.winding_c).abs() < 1e-6 && (late.housing_c - rest.housing_c).abs() < 1e-6);
    assert_eq!(FLAT.lasts(&l, COLD, 126.0, 1e5), None);

    let l = Load { copper_watts: 15.0 * 15.0 * 0.463, other_watts: 0.0, air_c };
    assert_eq!(FLAT.rest(&l), None);
    let t = FLAT.lasts(&l, COLD, 125.0, 60.0).unwrap();
    println!("15 A into a motor that stands still: {t:.2} s to 125 C");
    assert!((FLAT.after(&l, COLD, t).winding_c - 125.0).abs() < 1e-6);
    assert_eq!(FLAT.lasts(&l, Warm { winding_c: 130.0, housing_c: 40.0 }, 125.0, 60.0), Some(0.0));
    // Without any cooling at all it would be this fast.
    let joules = FLAT.winding_s / FLAT.winding_k_w;
    let alone = joules / (l.copper_watts * 3.93e-3) * f64::ln((1.0 + 3.93e-3 * 105.0) / (1.0 + 3.93e-3 * 5.0));
    assert!(t > alone && t < 1.2 * alone, "{t} {alone}");
}
