//! How a board gets warm while a load lasts: a stalled motor, an alarm. docs/PHYSICS.md, "While a
//! load lasts", says what stores heat here and what does not.

use super::*;
use crate::judge::board_limit_c;
use crate::pulse::{COPPER_CAPACITY, LAMINATE_CAPACITY};

/// The runs of the simulator are averaged over a second; nobody asks for less than a tenth of that.
const FIRST_STEP: f64 = 0.02;
/// Every step is so many times longer than the last one: temperatures creep up ever more slowly.
const LONGER: f64 = 1.25;
/// Joules per gram and kelvin of a part: those of copper, which is what the heavy ones are made of. Ferrite, ceramics and resin
/// hold about twice as much; only solder, gold and lead hold less, and no part is made of them.
const PART_CAPACITY: f64 = 0.385;
/// Joules per cubic metre and kelvin of a printed wall. An estimate, on the low side: 1.04 to 1.27 g/cm3 of about 1.1 J/gK or more.
/// Nobody who sells the plastic says it.
const PLASTIC_CAPACITY: f64 = 1.1e6;
/// 2700 kg/m3 of 897 J/kgK.
const ALUMINIUM_CAPACITY: f64 = 2.42e6;
/// After a day a board is as warm as it gets.
const LONGEST: f64 = 86_400.0;

struct Store {
    /// Joules per kelvin and node.
    joules: Vec<f64>,
    bodies: Vec<Mass>,
    /// Watts of the load, the measure for what a solution may miss.
    produced: f64,
}

/// Of a part, what lies above one piece of copper under its pads. It takes its heat from there, through what lies between the
/// board and the inside, and not from the inside itself: a chip gets hot long before its housing does.
struct Mass {
    land: usize,
    /// Watts per kelvin between them.
    through: f64,
    /// Joules per kelvin.
    joules: f64,
    /// Kelvin above the room.
    rise: f64,
}

/// Temperatures `seconds` after a load came that makes the heat `then`, on a board that was at rest
/// with the heat `before`.
pub fn heat_after(d: &Design, l: &Layout, before: &Heats, then: &Heats, ambient_c: f64, seconds: f64) -> ThermalReport {
    let (mut m, cell_mm) = rested(d, l, before, then, ambient_c);
    m.follow(seconds, |_, _, _| false);
    let mut out = m.report(ambient_c, cell_mm, 0.0);
    m.without_own(&mut out, |m| {
        m.start(before, then);
        m.follow(seconds, |_, _, _| false);
    });
    out
}

/// Seconds until what gets too hot in `lasting` is too hot, when the load of that comes to a board
/// at rest with the heat `before`.
pub fn endurance(d: &Design, l: &Layout, before: &Heats, then: &Heats, lasting: &ThermalReport) -> Endurance {
    let too_hot = lasting.parts.iter().filter_map(|p| Some((p, p.limit_c?))).filter(|(p, limit)| p.judged_c() > *limit);
    let (by_others, open): (Vec<_>, Vec<_>) = too_hot.partition(|(p, _)| p.without_own_c.is_some());
    let named = |all: Vec<(&PartHeat, f64)>| -> Vec<(PartId, f64)> { all.into_iter().map(|(p, limit)| (p.part, limit)).collect() };
    let board = lasting.board_c.iter().any(|c| f64::from(*c) > board_limit_c(d));
    let mut out = Endurance::default();
    if by_others.is_empty() && open.is_empty() && !board {
        return out;
    }
    let cell_mm = cell(d);
    let still = Model::new(d, l, before.watts, lasting.ambient_c + KELVIN, cell_mm / 2.0);
    // What only the others heat is looked at without its own heat, each by itself.
    let mut looks = vec![(None, named(open), board)];
    looks.extend(named(by_others).into_iter().map(|x| (Some(x.0), vec![x], false)));
    let look = |(silent, open, board): &(Option<PartId>, Vec<(PartId, f64)>, bool)| {
        let (mut m, mut found) = (Model { silent: *silent, ..still.clone() }, Endurance::default());
        if !open.is_empty() || *board {
            m.start(before, then);
            crossings(&mut m, cell_mm, lasting, open.clone(), *board, &mut found);
        }
        found
    };
    for found in share::each(&looks, look) {
        out.parts.extend(found.parts);
        out.board = out.board.or(found.board);
    }
    out
}

/// Follows the load until each of `open`, and the board if it is asked about, is as warm as its limit.
fn crossings(m: &mut Model, cell_mm: f64, lasting: &ThermalReport, mut open: Vec<(PartId, f64)>, mut board: bool, out: &mut Endurance) {
    let (ambient_c, board_limit_c) = (lasting.ambient_c, board_limit_c(m.d));
    let look = |m: &Model| -> (Vec<f64>, f64) {
        let r = m.report(ambient_c, cell_mm, 0.0);
        (r.parts.iter().map(|p| p.junction_c).collect(), r.board_c.iter().fold(f32::MIN, |a, b| a.max(*b)).into())
    };
    let ids: Vec<PartId> = lasting.parts.iter().map(|p| p.part).collect();
    let mut last = look(m);
    m.follow(LONGEST, |m, now, step| {
        let here = look(m);
        let crossed = |a: f64, b: f64, limit: f64| {
            (b > limit).then(|| now - step * if b > a { ((b - limit) / (b - a)).clamp(0.0, 1.0) } else { 1.0 })
        };
        open.retain(|(part, limit)| {
            let i = ids.iter().position(|p| p == part).unwrap_or_default();
            let at = crossed(last.0[i], here.0[i], *limit);
            out.parts.extend(at.map(|at| (*part, at)));
            at.is_none()
        });
        if board && let Some(at) = crossed(last.1, here.1, board_limit_c) {
            (out.board, board) = (Some(at), false);
        }
        last = here;
        open.is_empty() && !board
    });
}

/// A board at rest under `before` that from now on is heated by `then`.
fn rested<'a>(d: &'a Design, l: &'a Layout, before: &Heats, then: &Heats, ambient_c: f64) -> (Model<'a>, f64) {
    let cell_mm = cell(d);
    let mut m = Model::new(d, l, before.watts, ambient_c + KELVIN, cell_mm / 2.0);
    m.start(before, then);
    (m, cell_mm)
}

impl Model<'_> {
    fn start(&mut self, before: &Heats, then: &Heats) {
        self.load(before);
        self.settle();
        self.load(then);
    }

    /// What stores heat: laminate and copper of the board, the walls of an enclosure, and the parts and heat sinks of which
    /// somebody says what they weigh. The others follow at once.
    fn store(&self) -> Store {
        let mut joules = vec![0.0; self.nodes];
        // Slices reach from the middle of one foil to that of the next, laminate only from face to face.
        for (upper, sheet) in self.d.board.dielectrics().iter().enumerate() {
            let slices = self.planes[upper + 1]..self.planes[upper];
            let each = LAMINATE_CAPACITY * sheet.mm * 1e-3 / slices.len() as f64 / 2.0;
            for (slice, (p, piece)) in slices.flat_map(|s| self.laminate.pieces.iter().enumerate().map(move |piece| (s, piece))) {
                for plane in [slice, slice + 1] {
                    joules[self.laminate_node(plane, p)] += each * piece.area * SQUARE_MM;
                }
            }
        }
        for (layer, sheet) in self.copper.iter().enumerate() {
            for (c, piece) in sheet.pieces.iter().enumerate() {
                joules[self.copper_node(layer, c)] = COPPER_CAPACITY * piece.area * SQUARE_MM * self.foils[layer].um * 1e-6;
            }
        }
        for s in &self.sinks {
            joules[s.node] += s.sink.stores;
        }
        if let (Some(inside), Some(e), Some((x, y, z))) = (self.inside, &self.d.enclosure, self.d.outer_mm()) {
            // Without its bottom, which takes no heat here.
            let volume = (x * y + 2.0 * (x + y) * z) * SQUARE_MM * e.wall_mm * 1e-3;
            let each = if e.material == "ALU" { ALUMINIUM_CAPACITY } else { PLASTIC_CAPACITY };
            [inside.inner, inside.outer].into_iter().for_each(|face| joules[face] += each * volume / 2.0);
        }
        let of_part = |p: &PartNode| {
            let all = self.d.def(p.part).mass_g.unwrap_or(0.0) * PART_CAPACITY;
            let (down, rise) = (p.down, &self.rise);
            let on =
                move |(land, share): &(usize, f64)| Mass { land: *land, through: down * share, joules: all * share, rise: rise[*land] };
            p.lands.iter().filter(move |_| all > 0.0).map(on).collect::<Vec<_>>()
        };
        let bodies = self.parts.iter().flat_map(of_part).collect();
        Store { joules, bodies, produced: self.fed().iter().map(|f| f.1.abs()).sum() }
    }

    /// Goes on for `seconds`, or until `enough` says so of the model, the time and the last step.
    fn follow(&mut self, seconds: f64, mut enough: impl FnMut(&Self, f64, f64) -> bool) {
        let mut store = self.store();
        let (mut now, mut step) = (0.0, FIRST_STEP);
        while now < seconds {
            let length = step.min(seconds - now);
            self.advance(&mut store, length);
            now += length;
            if enough(self, now, length) {
                return;
            }
            step *= LONGER;
        }
    }

    /// One step with the method of Alexander (SDIRK2), which also holds for what stores nothing.
    /// Air and resistances are those at the temperatures on which each half builds.
    fn advance(&mut self, store: &mut Store, seconds: f64) {
        let share = 1.0 - 0.5f64.sqrt();
        let before = self.rise.clone();
        let bodies: Vec<f64> = store.bodies.iter().map(|b| b.rise).collect();
        self.half(store, &before, share * seconds);
        let on = (1.0 - share) / share;
        let base: Vec<f64> = before.iter().zip(&self.rise).map(|(a, b)| a + on * (b - a)).collect();
        store.bodies.iter_mut().zip(bodies).for_each(|(b, a)| b.rise = a + on * (b.rise - a));
        self.half(store, &base, share * seconds);
    }

    /// The bodies of the parts begin where they are, everything else at `base`.
    fn half(&mut self, store: &mut Store, base: &[f64], seconds: f64) {
        let (mut net, _) = self.network();
        for (node, (joules, from)) in store.joules.iter().zip(base).enumerate().filter(|(_, (j, _))| **j > 0.0) {
            net.hold(node, joules / seconds, *from);
        }
        // What a body ends at follows from its land alone, so that it needs no place in the network.
        for b in &store.bodies {
            let held = b.joules / seconds;
            net.hold(b.land, b.through * held / (b.through + held), b.rise);
        }
        net.solve(&mut self.rise, 1e-5 * store.produced);
        for b in &mut store.bodies {
            let held = b.joules / seconds;
            b.rise = (held * b.rise + b.through * self.rise[b.land]) / (held + b.through);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{design, lug, net, part, put, rectangle};

    /// A strip of copper on both sides, heated at one end, cooled alike everywhere: the solution of
    /// the fin at rest and the series of cosines on the way there.
    #[test]
    fn strip_heated_at_its_end() {
        let (long, wide) = (60.0, 4.0);
        let mut d = design(&format!(
            "{}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug {{ bottom }}; a.P -- V; b.P -- GND }}",
            lug("Lug", 1.0, wide)
        ));
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm) = (long, wide, 0.0);
        let mut l = Layout::default();
        put(&d, &mut l, &[("a", 0.5, wide / 2.0, 0.0), ("b", 0.5, wide / 2.0, 0.0)]);
        l.placements.iter_mut().find(|p| p.part == part(&d, "b")).unwrap().face = Face::Bottom;
        let whole = vec![rectangle(0.0, 0.0, long, wide)];
        l.pours = Face::ALL.map(|side| Pour { net: 0, layer: d.board.copper(side), polygons: whole.clone() }).to_vec();
        let even = 40.0;
        // Half of the board, from its middle plane to the copper. Along the strip it is a sum of
        // cosines, and so it is across the laminate: `tan` has one root in each of its branches.
        let (length, across, half) = (long * 1e-3, wide * 1e-3, 0.5 * d.board.dielectrics()[0].mm * 1e-3);
        let (sheet, held) = (COPPER * 35e-6, COPPER_CAPACITY * 35e-6);
        let exact = |x: f64, t: f64| {
            let along = |n: u32| {
                let k2 = (f64::from(n) * PI / length).powi_(2);
                let rate = |u: f64| (LAMINATE_ACROSS * u * u + LAMINATE_ALONG * k2) / LAMINATE_CAPACITY;
                let miss = |u: f64| sheet * k2 + even - held * rate(u) - LAMINATE_ACROSS * u * (u * half).tan_();
                let branch = |m: u32| {
                    let quarter = PI / 2.0 / half;
                    let (mut low, mut high) = ((2.0 * f64::from(m) - 1.0).max(0.0) * quarter, (2.0 * f64::from(m) + 1.0) * quarter);
                    for _ in 0..80 {
                        let u = (low + high) / 2.0;
                        if miss(u) > 0.0 { low = u } else { high = u }
                    }
                    let u = (low + high) / 2.0;
                    let stored = LAMINATE_CAPACITY * (half / 2.0 + (2.0 * u * half).sin_() / (4.0 * u)) + held * (u * half).cos_().powi_(2);
                    (u * half).cos_().powi_(2) / (stored * rate(u)) * (1.0 - (-rate(u) * t).exp_())
                };
                let k = k2.sqrt();
                // The land is a millimetre long.
                let spread = if n == 0 { 1.0 } else { 2.0 * (k * 1e-3).sin_() / (k * 1e-3) };
                0.5 / (length * across) * spread * (k * x).cos_() * (0..60).map(branch).sum::<f64>()
            };
            (0..400).map(along).sum::<f64>()
        };
        for seconds in [1.0, 3.0, 20.0, 1000.0] {
            let mut m = Model::new(&d, &l, &[0.0, 0.0], 293.0, 0.5);
            m.exchanges.iter_mut().for_each(|e| {
                let flat = matches!(e.law, Law::Open(_)) && e.area > 0.0;
                e.law = Law::Even(if flat { even } else { 0.0 });
            });
            // The narrow sides were pushed last; they take no part.
            let rim = (m.slices.len() + 1) * m.laminate.pieces.iter().filter(|p| p.rim > 0.0).count();
            let faces = m.exchanges.len() - rim;
            m.exchanges[faces..].iter_mut().for_each(|e| e.law = Law::Even(0.0));
            m.rise = vec![0.0; m.nodes];
            m.load(&Heats { watts: &[0.5, 0.5], ..Heats::default() });
            m.follow(seconds, |_, _, _| false);
            let r = m.report(20.0, 1.0, 0.0);
            for x in [2.5, 10.5, 30.5, 59.5] {
                let found = f64::from(r.board_c[r.columns + x as usize]) - 20.0;
                let right = exact(x * 1e-3, seconds);
                println!("{seconds} s, {x} mm: {found:.3} {right:.3}");
                assert!(
                    (found - right).abs() < (if seconds < 3.0 { 0.055 } else { 0.01 }) * exact(2.5e-3, seconds),
                    "{seconds} s, {x} mm: {found} {right}"
                );
            }
        }
    }

    /// A board of nothing but its two lands, which hangs on what the test gives it and on no air.
    fn alone(text: &str) -> (Design, Layout) {
        let mut d = design(text);
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm) = (10.0, 10.0, 0.0);
        let mut l = Layout::default();
        put(&d, &mut l, &[("a", 5.0, 5.0, 0.0), ("b", 5.0, 5.0, 0.0)]);
        l.placements.iter_mut().find(|p| p.part == part(&d, "b")).unwrap().face = Face::Bottom;
        (d, l)
    }
    const TWO: &str = "device T { net V 3.3V; net GND ground; a: Lug; b: Lug { bottom }; a.P -- V; b.P -- GND }";

    /// Heat that a motor gives to a heat sink of 40 g of aluminium, 5 K/W from the air: `P R (1 - exp(-t / R C))`.
    #[test]
    fn a_heat_sink_gets_warm_by_its_weight() {
        let (mut d, l) = alone(&format!("{}{TWO}", lug("Lug", 9.0, 9.0)));
        let sink = |stores| HeatSink {
            side: Face::Bottom,
            x_mm: 5.0,
            y_mm: 5.0,
            width_mm: 10.0,
            height_mm: 10.0,
            to_air: 5.0,
            // The board hardly knows of it.
            through: 1e5,
            gap: None,
            watts: 8.0,
            stores,
        };
        let stores = 40.0 * 0.897;
        for (stores, seconds) in [(stores, 10.0), (stores, 180.0), (stores, 2000.0), (0.0, 1.0)] {
            d.board.heatsinks = vec![sink(stores)];
            let mut m = Model::new(&d, &l, &[0.0, 0.0], 293.0, 0.5);
            m.rise = vec![0.0; m.nodes];
            m.load(&Heats { watts: &[0.0, 0.0], ..Heats::default() });
            m.follow(seconds, |_, _, _| false);
            let found = m.report(20.0, 1.0, 0.0).sinks[0].sink_c - 20.0;
            let right = 40.0 * if stores > 0.0 { 1.0 - (-seconds / (5.0 * stores)).exp_() } else { 1.0 };
            println!("{stores} J/K, {seconds} s: {found:.3} {right:.3}");
            assert!((found / right - 1.0).abs() < 0.005, "{seconds} s: {found} {right}");
        }
    }

    /// A small board that nothing cools, evenly heated, with a heavy part on it: the board and the part are two stores
    /// with one resistance between them, and that has a solution. In the end both hold their share of the heat.
    #[test]
    fn a_heavy_part_takes_its_heat_from_the_board() {
        let after = |grams: &str, seconds: f64| {
            let rated = format!("part Lug {{ rating {{ theta-jb 200C/W }}; {grams}");
            let (mut d, l) = alone(&format!("{}{TWO}", lug("Lug", 9.9, 9.9).replacen("part Lug {", &rated, 1)));
            d.board.thickness_mm = 0.4;
            let mut m = Model::new(&d, &l, &[0.0, 0.0], 293.0, 0.5);
            m.exchanges.iter_mut().for_each(|e| e.law = Law::Even(0.0));
            m.rise = vec![0.0; m.nodes];
            m.load(&Heats { watts: &[0.25, 0.25], ..Heats::default() });
            m.follow(seconds, |_, _, _| false);
            let joules = m.store().joules;
            let board: f64 = joules.iter().sum();
            (joules.iter().zip(&m.rise).map(|(j, rise)| j * rise).sum::<f64>() / board, board)
        };
        // Both sides carry the same, so that heat has no way to go but up.
        let (held, through) = (2.0 * 2.0 * PART_CAPACITY, 2.0 / 200.0);
        for seconds in [3.0, 10.0, 60.0] {
            let ((found, board), (light, _)) = (after("mass 2g;", seconds), after("", seconds));
            let rate = through * (1.0 / board + 1.0 / held);
            // The faces, where the parts are, stay ahead of the mean of the laminate by `q h / 3 k`, `h` being half of it.
            let ahead = 0.25 / 1e-4 * 0.2e-3 / (3.0 * LAMINATE_ACROSS);
            let last = 0.5 / board / rate;
            let apart = last + (ahead - last) * (-rate * seconds).exp_() - ahead;
            let right = (0.5 * seconds + held * apart) / (board + held);
            println!("{seconds} s: {found:.3} {right:.3}, without {light:.3} {:.3}", 0.5 * seconds / board);
            assert!((light * board / 0.5 / seconds - 1.0).abs() < 0.005, "{light}");
            assert!((found / right - 1.0).abs() < 0.01, "{seconds} s: {found} {right}");
        }
    }

    /// The walls of a closed box: they hold what their volume does, without the bottom.
    #[test]
    fn walls_hold_what_they_weigh() {
        let of = |material: &str| {
            let text = format!(
                "{}{}",
                lug("Lug", 9.0, 9.0),
                TWO.replacen("{ net", &format!("{{ enclosure {{ wall 2mm; material \"{material}\" }}; net"), 1)
            );
            let (d, l) = alone(&text);
            let (x, y, z) = d.outer_mm().unwrap();
            let mut m = Model::new(&d, &l, &[0.0, 0.0], 293.0, 0.5);
            m.rise = vec![0.0; m.nodes];
            let inside = m.inside.unwrap();
            let joules = m.store().joules;
            (joules[inside.inner] + joules[inside.outer], (x * y + 2.0 * (x + y) * z) * 2.0 * 1e-9)
        };
        let (found, volume) = of("PLA");
        assert!((found / volume / PLASTIC_CAPACITY - 1.0).abs() < 1e-9 && volume > 0.0, "{found} {volume}");
    }

    /// AO3400A on a square inch of 2 oz copper: its datasheet states 100 K/W at rest and 70 within
    /// ten seconds, typical values, 125 and 90 at most.
    #[test]
    fn ten_seconds_of_a_transistor() {
        let mut d = design(
            "use transistor/ao3400a, connector/header
            device T { net V 3.3V; net GND ground; q: Ao3400a; j: Header4; q.S -- GND; q.G -- j.P1; q.D -- V; j.P2 -- V; j.P3 -- GND }",
        );
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (25.4, 25.4, 0.0, 70.0);
        let mut l = Layout::default();
        put(&d, &mut l, &[("q", 12.7, 12.7, 0.0)]);
        l.pours = vec![Pour { net: net(&d, "V"), layer: Copper(0), polygons: vec![rectangle(0.0, 0.0, 25.4, 25.4)] }];
        let q = part(&d, "q");
        let mut watts = vec![0.0; d.parts.len()];
        watts[q] = 1.0;
        let then = Heats { watts: &watts, ..Heats::default() };
        let of = |r: &ThermalReport| r.parts.iter().find(|p| p.part == q).unwrap().junction_c - 25.0;
        let rest = of(&heat(&d, &l, &watts, 25.0));
        let at = |seconds: f64| of(&heat_after(&d, &l, &Heats::default(), &then, 25.0, seconds));
        println!("1 s {:.1}, 10 s {:.1}, 100 s {:.1}, 3000 s {:.1}, at rest {rest:.1}", at(1.0), at(10.0), at(100.0), at(3000.0));
        assert!((at(3000.0) / rest - 1.0).abs() < 2e-3);
        assert!((0.75 * 70.0..=1.25 * 70.0).contains(&at(10.0)));
    }
}
