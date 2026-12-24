//! What an enclosure can be printed from.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plastic {
    pub name: &'static str,
    /// Grams per cubic centimetre.
    pub density: f64,
    /// Dollars per kilogram, the MH Build series of matterhackers.com.
    pub usd_per_kg: f64,
    /// W/mK, printed solid.
    pub conductivity: f64,
    /// Where a bar of it gives way under 0.45 MPa, °C, by the filament guide of Bambu Lab.
    pub soft_c: f64,
}

pub const PLASTICS: [Plastic; 4] = [
    Plastic { name: "PLA", density: 1.24, usd_per_kg: 19.99, conductivity: 0.13, soft_c: 57.0 },
    Plastic { name: "PETG", density: 1.27, usd_per_kg: 20.99, conductivity: 0.20, soft_c: 69.0 },
    Plastic { name: "ABS", density: 1.04, usd_per_kg: 19.99, conductivity: 0.17, soft_c: 87.0 },
    Plastic { name: "ASA", density: 1.07, usd_per_kg: 29.99, conductivity: 0.17, soft_c: 100.0 },
];

impl Plastic {
    pub fn named(name: &str) -> Option<Plastic> {
        PLASTICS.into_iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }
}
