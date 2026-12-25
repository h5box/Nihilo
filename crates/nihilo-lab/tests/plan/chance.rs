//! Good boards as chance makes them. What differs, and by how much, is written down here
//! once more from the data sheets: a value that the plan forgets to vary while it makes its
//! limits, or varies too little, fails a board here.

use nihilo_ir::*;
use nihilo_lab::plan::bench::Room;

/// Numbers from 0 to 1 (splitmix64).
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// Board number `seed` and the room it is tested in: 15 to 35 °C, on a supply that is off by
/// 2 % at most. `asleep` is the same board before it gets any power.
pub fn board(d: &Design, seed: u64, asleep: bool) -> (Design, Room) {
    let mut random = Random(seed);
    let mut board = d.clone();
    for (id, _) in d.real_parts() {
        for (e, element) in d.parts[id].elements.iter().zip(&mut board.parts[id].elements) {
            for (param, value) in &mut element.params {
                *value = piece(d, id, e, param, *value, asleep, &mut random);
            }
        }
        let mut own = d.def(id).clone();
        for s in &mut own.stimuli {
            if let (Some(range), Some((low, high))) = (s.range, share(&s.name)) {
                let share = random.between(low, high);
                // One controller or the other, nothing in between.
                let share = if s.name == "ssd1306" { share.round() } else { share };
                s.default.value = range.min + (range.max - range.min) * share;
            }
        }
        board.parts[id].def = board.defs.len();
        board.defs.push(own);
    }
    (board, Room { celsius: random.between(15.0, 35.0), supply: random.between(0.98, 1.02), opens: random.between(0.2, 3.0) })
}

/// What somebody reads who measures what is around this board: thermometers are off by up
/// to 1 K and what stands beside them has another warmth, together 2 K, and the hygrometers
/// people have in a room by 5 %, 8 with the warmth.
pub fn measured(plan: &TestPlan, d: &Design, board: &Design, room: &Room, seed: u64) -> Vec<f64> {
    let mut random = Random(seed ^ 0x5eed);
    let mut one = |a: &Around| match a.name.as_str() {
        "temperature" => room.celsius + random.between(-2.0, 2.0),
        "humidity" => {
            let there = d.real_parts().find_map(|(id, _)| board.def(id).stimuli.iter().find(|s| s.name == a.name));
            there.unwrap().default.value + random.between(-0.08, 0.08)
        }
        other => panic!("nobody has written down how people measure `{other}`"),
    };
    plan.around.iter().map(&mut one).collect()
}

/// This value on one piece of many.
fn piece(d: &Design, part: PartId, e: &Element, param: &str, value: f64, asleep: bool, random: &mut Random) -> f64 {
    // Voltage at which the same current flows, higher or lower by so much.
    let mut shifted = |low: f64, high: f64| value * (-random.between(low, high) / (e.params["n"] * 0.0257)).exp();
    let share = match (d.def(part).class, e.kind, param) {
        // UNI-ROYAL 0603, code F.
        (PartClass::Resistor, _, "ohms") => (0.99, 1.01),
        // Pull-ups and the like inside a module or a chip: nobody says.
        (_, ElementKind::Resistor, "ohms") => (0.8, 1.2),
        // X5R and X7R, code K, and up to 10 % less for heat and age.
        (_, ElementKind::Capacitor, "farads") => (0.8, 1.1),
        // MLT-8530: 16 ohm, 3 more or less.
        (_, ElementKind::Inductor, "dcr") => (13.0 / 16.0, 19.0 / 16.0),
        (_, ElementKind::Inductor, "henries") => (0.8, 1.2),
        // KT-0603G: 2.5 to 3.1 V where the typical curve has 2.64 V. KT-0603R: 1.8 to 2.4 V,
        // typically 2.08 V.
        (PartClass::Led, ElementKind::Diode, "is") if d.parts[part].options["color"] == "green" => return shifted(-0.14, 0.46),
        (PartClass::Led, ElementKind::Diode, "is") => return shifted(-0.28, 0.32),
        // Other diodes: the sheets name no least voltage.
        (_, ElementKind::Diode, "is") => return shifted(-0.03, 0.03),
        (_, ElementKind::Diode, "rs") => (0.8, 1.2),
        // AO3400A: 0.65 to 1.45 V, typically 1.05 V.
        (_, ElementKind::Nmos, "vto") => return value + random.between(-0.4, 0.4),
        (_, ElementKind::Nmos, "kp") => (0.8, 1.2),
        // AP2112K-3.3: 98.5 to 101.5 %; 55 uA for itself, 80 uA at most; it drops 125 mV at
        // 300 mA, 200 mV at most.
        (_, ElementKind::Ldo, "volts") => (0.985, 1.015),
        (_, ElementKind::Ldo, "iq") => (if asleep { 0.0 } else { 0.7 }, 80.0 / 55.0),
        (_, ElementKind::Ldo, "dropout_ohms") => (0.7, 1.6),
        (_, ElementKind::Load, "amps") => (if asleep { 0.0 } else { 0.75 }, 1.25),
        _ => (1.0, 1.0),
    };
    value * random.between(share.0, share.1)
}

/// The part of its range in which a property lies on good boards in a factory; none for
/// what a person or the air does.
fn share(stimulus: &str) -> Option<(f64, f64)> {
    Some(match stimulus {
        "pressed" | "temperature" => return None,
        // Of the air: 20 to 80 %.
        "humidity" => (0.2, 0.8),
        // Of the sensor.
        "deviation" | "slowness" => (0.0, 1.0),
        "noise" => (0.0, 1.0 / 3.0),
        // Of the display.
        "ssd1306" => (0.0, 1.0),
        // Of the chip: -1.2 to 1.6 % between 0 and 70 °C, of a range of 2.2 % either way.
        "clock-error" => (0.23, 0.86),
        "slow-clock" | "reference" | "adc-error" => (0.0, 1.0),
        // Of the button, up to 10 ms.
        "bounce" => (0.0, 0.5),
        other => panic!("nobody has written down how `{other}` differs from board to board"),
    })
}
