//! Small boards for the tests of the modules beside this one.

use super::Care;
use super::raster::Raster;
use super::scene::{Kind, Scene, Sheets, Terminal};
use super::search::{DIRECTIONS, Path};
use nihilo_geom::place::Footing;
use nihilo_geom::{Point, Shape};
use nihilo_ir::{Copper, Design, Face, NetId, Placement};
use nihilo_lang::{Project, compile};

/// SplitMix64.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        super::lot(self.0, 0)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn within(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next() as f64 / u64::MAX as f64
    }
}

/// Fine pads, pads with a hole, unplated holes, keep-outs: a device with one of
/// each.
pub fn device() -> Design {
    let mut project = Project::detached();
    let source = "use passive, connector/header, sensor/sht40, power/usb-c-3v3
        device T {
            net V5 5V
            net V3 3.3V
            net GND ground
            usb: UsbPower
            usb.vbus -- V5
            usb.v3v3 -- V3
            usb.gnd -- GND
            j: Header4
            j.P1 -- V5
            j.P2 -- GND
            j.P3 -- V3
            V3 -- r: Res(1k) -- j.P4
            t: Sht40
            t.VDD -- V3
            t.VSS -- GND
            V3 -- ra: Res(10k) -- t.SDA
            V3 -- rb: Res(10k) -- t.SCL
            board { size 26mm x 21mm; corner 2mm; screws \"M2\" inset 3mm; test-points none }
        }";
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// The same with 48 V instead of 5 V.
pub fn high() -> Design {
    let mut d = device();
    d.nets.iter_mut().filter(|n| n.name == "V5").for_each(|n| n.volts = Some(48.0));
    d
}

/// With 200 V beside the 48 V: two nets that keep more than `clearance`, and not the same.
pub fn unequal() -> Design {
    let mut d = high();
    d.nets.iter_mut().filter(|n| n.name == "V3").for_each(|n| n.volts = Some(200.0));
    d
}

/// A chip with 0.65 mm from pin to pin, wide tracks, and 31 V beside ground: the pins as in `examples/joint24`.
pub fn protected() -> Design {
    let mut project = Project::detached();
    let source = "use passive, connector/header, power/lm74502
        device T {
            net VIN 24V
            net LET 31V
            net GND ground
            let_in: Lm74502
            let_in.VS -- VIN
            let_in.SRC -- LET
            let_in.GND -- GND
            let_in.OV -- GND
            VIN -- up: Res(47k) -- let_in.EN_UVLO -- down: Res(6.8k) -- GND
            let_in.VCAP -- cpump: Cap(220nF, volts: 50V) -- VIN
            let_in.GATE -- slow: Res(1k) -- cslow: Cap(22nF, volts: 50V) -- GND
            j: Header4
            j.P1 -- VIN
            j.P2 -- LET
            j.P3 -- GND
            j.P4 -- GND
            board { size 20mm x 16mm; rules { track 0.15mm; power-track 0.4mm; clearance 0.15mm; via 0.45mm drill 0.3mm }; test-points none }
        }";
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// Parts anywhere, at any angle, also over each other and over the edge.
pub fn scattered(d: &Design, r: &mut Random) -> Vec<Placement> {
    let place = |(part, _)| Placement {
        part,
        x_mm: r.within(0.0, d.board.width_mm),
        y_mm: r.within(0.0, d.board.height_mm),
        rot_deg: if r.below(2) == 0 { 45.0 * r.below(8) as f64 } else { r.within(0.0, 360.0) },
        face: Face::ALL[r.below(2)],
    };
    d.real_parts().map(place).collect()
}

/// Those of the scattered parts that lie on the board and beside each other, as a
/// placer leaves them.
pub fn spread(d: &Design, r: &mut Random) -> Vec<Placement> {
    let mut kept: Vec<Placement> = Vec::new();
    for p in (0..5).flat_map(|_| scattered(d, r)) {
        if kept.iter().any(|k| k.part == p.part) {
            continue;
        }
        kept.push(p);
        let s = Scene::new(d, &kept, &Care::default());
        let (new, old): (Vec<&Terminal>, Vec<&Terminal>) = s.pads.iter().partition(|t| t.part == p.part);
        let inside = |t: &&Terminal| t.shape.polygon(0.01).into_iter().all(|q| s.inside(q, 0.0));
        let holes = |t: &Terminal| s.holes.iter().filter(|h| !h.plated).all(|h| h.shape.distance(&t.shape) > 0.4);
        if !new.iter().all(|t| inside(t) && holes(t) && old.iter().all(|o| o.shape.distance(&t.shape) > 0.4)) {
            kept.pop();
        }
    }
    kept
}

/// Those that may stand where they are, as close to each other and to screws as it gets.
pub fn lawful(d: &Design, r: &mut Random) -> Vec<Placement> {
    let mut kept: Vec<Footing> = Vec::new();
    for p in (0..40).flat_map(|_| scattered(d, r)) {
        let new = Footing::new(d, &p);
        if new.clash_with_board(d).is_none() && kept.iter().all(|k| k.at.part != p.part && k.clash(&new).is_none()) {
            kept.push(new);
        }
    }
    kept.iter().map(|k| k.at).collect()
}

/// A walk over the raster, thin and wide, straight and diagonal, with vias.
pub fn walk(r: &Raster, rng: &mut Random) -> Path {
    let start = (r.ny / 2) * r.nx + r.nx / 2 + rng.below(2) * r.side();
    let mut path = Path { nodes: vec![start as u32], wide: Vec::new() };
    let mut d = 0;
    for _ in 0..200 {
        let a = path.nodes[path.nodes.len() - 1] as usize;
        let (x, y) = r.place(a);
        if x < 1 || y < 1 || x as usize + 1 >= r.nx || y as usize + 1 >= r.ny {
            break;
        }
        if rng.below(12) == 0 {
            d = rng.below(DIRECTIONS);
        }
        let drop = rng.below(50) == 0;
        let below = if a / r.side() + 1 < r.layers { a + r.side() } else { a - r.side() };
        path.nodes.push(if drop { below } else { a.wrapping_add_signed(r.steps()[d]) } as u32);
        path.wide.push(!drop && path.nodes.len() % 60 > 30);
    }
    path
}

/// A scene and its raster.
pub fn scene<'a>(d: &'a Design, r: &mut Random) -> (Scene<'a>, Raster) {
    let s = Scene::new(d, &scattered(d, r), &Care::default());
    let raster = Raster::new(&s);
    (s, raster)
}

/// A rectangular pad on the upper side.
pub fn pad(net: NetId, at: Point, size: (f64, f64)) -> Terminal {
    let shape = Shape::rect(at, size, 0.0, 0.0);
    Terminal {
        net: Some(net),
        part: 0,
        pin: None,
        shape,
        at,
        size,
        rot_deg: 0.0,
        corner: 0.0,
        on: Sheets::one(Copper::TOP),
        kind: Kind::Surface,
        hot: false,
        open: false,
        arm: None,
    }
}
