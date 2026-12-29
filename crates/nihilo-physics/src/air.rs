//! How surfaces give heat to air and to each other. Lengths in metres,
//! temperatures in kelvin, coefficients in watts per square metre and kelvin.

use nihilo_ir::math::Exact as _;
/// Of solder mask, plastic and laminate alike.
pub const EMISSIVITY: f64 = 0.9;
const STEFAN_BOLTZMANN: f64 = 5.670e-8;
const GRAVITY: f64 = 9.81;
/// Of air, nearly the same from 0 to 100 C.
const PRANDTL: f64 = 0.71;

/// Conductivity of dry air at sea level. The powers follow the tables of
/// Incropera & DeWitt within 1 % from 250 to 400 K.
fn conductivity(kelvin: f64) -> f64 {
    0.0263 * (kelvin / 300.0).powf_(0.86)
}

/// Kinematic viscosity, m2/s.
fn viscosity(kelvin: f64) -> f64 {
    1.589e-5 * (kelvin / 300.0).powf_(1.77)
}

/// Rayleigh number: what drives the flow over what brakes it.
fn rayleigh(length: f64, warm: f64, cold: f64) -> f64 {
    let film = (warm + cold) / 2.0;
    let diffusivity = 2.25e-5 * (film / 300.0).powf_(1.85);
    GRAVITY / film * (warm - cold).abs() * length.powi_(3) / (viscosity(film) * diffusivity)
}

/// Natural convection around a box in the open: Culham, Yovanovich and Lee,
/// "Thermal modeling of isothermal cuboids and rectangular heat sinks cooled by
/// natural convection", IEEE Trans. CPMT-A 18, 1995, equations 1 to 5.
#[derive(Clone, Copy, Debug)]
pub struct Cuboid {
    /// Root of the surface.
    length: f64,
    /// What conduction alone gives.
    still: f64,
    drive: f64,
    /// Its two level sides: nobody says along which the air goes.
    sides: [f64; 2],
}

impl Cuboid {
    /// `height` is upright.
    pub fn new(width: f64, depth: f64, height: f64) -> Cuboid {
        let around = height * (width + depth);
        let half = width * depth + around;
        let slender = height / (width * depth).sqrt();
        let still = (3.192 + 1.868 * slender.powf_(0.76)) / (1.0 + 1.189 * slender).sqrt();
        let body = (2f64.sqrt() * around * (width + depth) / half.powf_(1.5)).powf_(0.25);
        let fluid = 0.670 / (1.0 + (0.5 / PRANDTL).powf_(9.0 / 16.0)).powf_(4.0 / 9.0);
        Cuboid { length: (2.0 * half).sqrt(), still, drive: fluid * body, sides: [width, depth] }
    }

    pub fn coefficient(&self, surface: f64, air: f64) -> f64 {
        let nusselt = self.still + self.drive * rayleigh(self.length, surface, air).powf_(0.25);
        nusselt * conductivity((surface + air) / 2.0) / self.length
    }

    /// The same while the air goes along it with `speed`, m/s. Where both are about as strong they help each other by up to a
    /// quarter, or hinder each other if the air goes down: only the stronger one counts.
    pub fn in_wind(&self, surface: f64, air: f64, speed: f64) -> f64 {
        let still = self.coefficient(surface, air);
        if speed <= 0.0 {
            return still;
        }
        still.max(self.sides.iter().map(|side| along_plate(*side, speed, surface, air)).fold(f64::INFINITY, f64::min))
    }
}

/// Through a flat layer of air between two plates. A thick layer that is heated
/// from below turns over: Hollands et al., "Free convective heat transfer across
/// inclined air layers", J. Heat Transfer 98, 1976, for the level case.
pub fn layer(thickness: f64, below: f64, above: f64) -> f64 {
    let still = conductivity((below + above) / 2.0) / thickness;
    let rayleigh = if below > above { rayleigh(thickness, below, above) } else { 0.0 };
    let cells = if rayleigh > 1708.0 { 1.44 * (1.0 - 1708.0 / rayleigh) } else { 0.0 };
    still * (1.0 + cells + ((rayleigh / 5830.0).cbrt_() - 1.0).max(0.0))
}

/// From where on, as a Reynolds number, the air along a smooth plate begins to whirl.
const WHIRLS: f64 = 5e5;

/// Mean coefficient of a plate of this length along which air goes with `speed`, m/s, all of it equally warm. Incropera & DeWitt,
/// "Fundamentals of heat and mass transfer", chapter 7: laminar from the edge on, and behind [`WHIRLS`] turbulent.
pub fn along_plate(length: f64, speed: f64, surface: f64, air: f64) -> f64 {
    let film = (surface + air) / 2.0;
    let reynolds = speed * length / viscosity(film);
    let nusselt = if reynolds <= WHIRLS { 0.664 * reynolds.sqrt() } else { 0.037 * reynolds.powf_(0.8) - 871.0 };
    nusselt * PRANDTL.cbrt_() * conductivity(film) / length
}

/// Between a surface and black surroundings.
pub fn glow(emissivity: f64, a: f64, b: f64) -> f64 {
    emissivity * STEFAN_BOLTZMANN * (a * a + b * b) * (a + b)
}

/// Between two surfaces that face each other.
pub fn glow_across(a: f64, b: f64) -> f64 {
    glow(1.0 / (2.0 / EMISSIVITY - 1.0), a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Figure 7 of the paper: Nu = 3.42 + 0.524 Ra^1/4 for a cube, and 3.89 +
    /// 0.594 Ra^1/4 for a level bar ten times as long as thick.
    #[test]
    fn cuboids_of_the_paper() {
        let cube = Cuboid::new(0.05, 0.05, 0.05);
        assert!((cube.still - 3.42).abs() < 0.01 && (cube.drive - 0.524).abs() < 0.002, "{cube:?}");
        assert!((Cuboid::new(0.5, 0.05, 0.05).drive - 0.594).abs() < 0.002);
    }

    /// Phoenix Contact, datasheet of housing 1019723: a board of 100 x 62 mm that
    /// stands upright in the open and is heated evenly gives off 5.55 W when it is
    /// 30 K warmer than the room.
    #[test]
    fn upright_board() {
        let (w, d, h, warm, room) = (0.1, 0.0016, 0.062, 328.0, 298.0);
        let all = Cuboid::new(w, d, h).coefficient(warm, room) + glow(EMISSIVITY, warm, room);
        let watts = all * 2.0 * (w * d + h * (w + d)) * 30.0;
        assert!((watts / 5.55 - 1.0).abs() < 0.1, "{watts}");
    }

    /// Churchill and Ozoe, "Correlations for laminar forced convection in flow over an isothermal flat plate", J. Heat Transfer 95, 1973: another
    /// fit for all fluids, for one place of the plate; the mean up to there is twice that. And the two pieces meet at their corner.
    #[test]
    fn air_along_a_plate() {
        let (length, warm, room) = (0.05, 353.0, 313.0);
        for speed in [0.5, 5.0, 50.0] {
            let film = (warm + room) / 2.0;
            let reynolds: f64 = speed * length / viscosity(film);
            let there = 0.3387 * (reynolds.sqrt() * PRANDTL.cbrt_()) / (1.0 + (0.0468 / PRANDTL).powf_(2.0 / 3.0)).powf_(0.25);
            let (found, right) = (along_plate(length, speed, warm, room), 2.0 * there * conductivity(film) / length);
            assert!((found / right - 1.0).abs() < 0.04, "{speed} m/s: {found} {right}");
        }
        let corner = WHIRLS * viscosity((warm + room) / 2.0) / length;
        let at = |share: f64| along_plate(length, corner * share, warm, room);
        assert!((at(1.0001) / at(0.9999) - 1.0).abs() < 0.005);
        // No wind changes nothing, a breath hardly anything, and a long side to the wind gives less.
        let body = Cuboid::new(0.05, 0.1, 0.0016);
        let still = body.coefficient(warm, room);
        assert_eq!((body.in_wind(warm, room, 0.0), body.in_wind(warm, room, 0.01)), (still, still));
        assert_eq!(body.in_wind(warm, room, 5.0), along_plate(0.1, 5.0, warm, room));
    }

    /// Usual numbers: 5 to 10 for a small board, radiation about 6 near room
    /// temperature, and still air in a gap of a few millimetres.
    #[test]
    fn usual_sizes() {
        let board = Cuboid::new(0.05, 0.038, 0.0016);
        let (warm, room) = (333.0, 293.0);
        let h = board.coefficient(warm, room);
        assert!((5.0..7.0).contains(&h), "{h}");
        assert!(board.coefficient(303.0, room) < h);
        assert!(Cuboid::new(0.1, 0.1, 0.0016).coefficient(warm, room) < h);
        let g = glow(EMISSIVITY, warm, room);
        assert!((6.0..6.5).contains(&g), "{g}");
        assert!((layer(0.005, warm, room) / (conductivity(313.0) / 0.005) - 1.0).abs() < 1e-9);
        // Globe and Dropkin measured 0.069 Ra^1/3 Pr^0.074 for a thick layer.
        let turning = layer(0.05, warm, room) / (conductivity(313.0) / 0.05);
        let measured = 0.069 * rayleigh(0.05, warm, room).cbrt_() * PRANDTL.powf_(0.074);
        assert!((turning / measured - 1.0).abs() < 0.15, "{turning} {measured}");
    }
}
