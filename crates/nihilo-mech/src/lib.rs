//! Printed parts around the board. A part is built up in layers along z, which
//! is also how it is printed; its side faces are planes and cylinders.
#![deny(clippy::disallowed_methods)]

mod boundary;
mod device;
pub use device::{Item, placed};
mod enclosure;
mod half;
mod jig;
mod mesh;
mod print;
mod solid;
mod step;

pub use enclosure::{AIR_MM, Enclosure, Reason, Screws, Trouble, enclosure, troubles};
pub use jig::{Reach, jig, obstacle};
pub use mesh::Mesh;
pub use print::how_to_print;
pub use solid::Solid;

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::exact::{circle, polygon, rounded_rect, subtract, union};

    /// What an enclosure is made of, in one of each kind.
    pub(crate) fn samples() -> Vec<Solid> {
        let mut plate = Solid::new("plate", "#2b2f36");
        plate.add(0.0, 3.0, &[polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)])]);
        plate.cut(1.0, 3.0, &[circle((5.0, 5.0), 2.0)]);
        plate.cut(0.0, 3.0, &[circle((15.0, 5.0), 1.5)]);

        let mut tray = Solid::new("tray", "#2b2f36");
        let outer = rounded_rect((0.0, 0.0), (55.0, 43.0), 3.0);
        let inner = rounded_rect((2.0, 2.0), (53.0, 41.0), 1.0);
        tray.add(0.0, 2.0, std::slice::from_ref(&outer));
        tray.add(2.0, 14.0, &subtract(&[outer], &[inner]));
        let posts = [(6.0, 6.0), (49.0, 6.0), (49.0, 37.0), (6.0, 37.0), (3.0, 20.0)];
        tray.add(2.0, 5.0, &posts.map(|p| circle(p, 2.9)));
        tray.cut(0.0, 5.0, &posts.map(|p| circle(p, 1.4)));
        // A plug through the front wall, and a slot at the rim of the side wall.
        tray.cut(5.5, 9.0, &[polygon(&[(22.0, -1.0), (32.0, -1.0), (32.0, 3.0), (22.0, 3.0)])]);
        tray.cut(12.0, 15.0, &[polygon(&[(52.0, 15.0), (56.0, 15.0), (56.0, 25.0), (52.0, 25.0)])]);

        let mut plunger = Solid::new("plunger", "#e0e0e0");
        plunger.add(0.0, 1.0, &[circle((0.0, 0.0), 3.0)]);
        plunger.add(1.0, 6.0, &[circle((0.0, 0.0), 2.0)]);
        plunger.add(-2.0, 0.0, &[rounded_rect((-1.0, -1.0), (1.0, 1.0), 0.5)]);

        let mut two = Solid::new("two bodies", "");
        two.add(0.0, 1.0, &union(&[circle((0.0, 0.0), 2.0)], &[circle((10.0, 0.0), 2.0)]));
        vec![plate, tray, plunger, two]
    }

    #[test]
    fn every_edge_has_two_faces() {
        for s in samples() {
            assert_eq!(s.flaw(), None, "{}", s.name);
            assert_eq!(s.bodies(), if s.name == "two bodies" { 2 } else { 1 });
        }
        let mut touching = Solid::new("touching", "");
        let square = |x, y| polygon(&[(x, y), (x + 1.0, y), (x + 1.0, y + 1.0), (x, y + 1.0)]);
        touching.add(0.0, 1.0, &[square(0.0, 0.0)]);
        touching.add(1.0, 2.0, &[square(1.0, 0.0)]);
        assert_eq!(touching.flaw().map(|p| (p[0], p[2])), Some((1.0, 1.0)));
    }

    #[test]
    fn volumes() {
        let pi = std::f64::consts::PI;
        let s = samples();
        assert!((s[0].volume() - (600.0 - 8.0 * pi - 6.75 * pi)).abs() < 1e-9);
        assert!((s[2].volume() - (9.0 * pi + 20.0 * pi + 2.0 * (4.0 - (4.0 - pi) * 0.25))).abs() < 1e-9);
        assert_eq!(s[2].bounds(), Some(([-3.0, -3.0, -2.0], [3.0, 3.0, 6.0])));
        assert_eq!(s[1].section(3.0).iter().map(|a| a.holes.len()).sum::<usize>(), 6);
    }
}
