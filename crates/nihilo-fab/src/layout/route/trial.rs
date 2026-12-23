//! Small boards for the tests of the modules beside this one.

use super::raster::Raster;
use super::scene::Scene;
use super::search::{DIRECTIONS, Path};
use nihilo_ir::{Design, Layer, Placement};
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

/// Parts anywhere, at any angle, also over each other and over the edge.
pub fn scattered(d: &Design, r: &mut Random) -> Vec<Placement> {
    let place = |(part, _)| Placement {
        part,
        x_mm: r.within(0.0, d.board.width_mm),
        y_mm: r.within(0.0, d.board.height_mm),
        rot_deg: if r.below(2) == 0 { 45.0 * r.below(8) as f64 } else { r.within(0.0, 360.0) },
        layer: Layer::ALL[r.below(2)],
    };
    d.real_parts().map(place).collect()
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
        path.nodes.push(if drop { r.across(a) } else { a.wrapping_add_signed(r.steps()[d]) } as u32);
        path.wide.push(!drop && path.nodes.len() % 60 > 30);
    }
    path
}

/// A scene and its raster.
pub fn scene<'a>(d: &'a Design, r: &mut Random) -> (Scene<'a>, Raster) {
    let s = Scene::new(d, &scattered(d, r));
    let raster = Raster::new(&s);
    (s, raster)
}
