//! Physical quantities. A [`Quantity`] always stores its value in the SI base
//! unit of its [`Unit`]; prefixes exist only in source text and in display.

use crate::math::Exact as _;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Dimensionless, including bare `10k`.
    One,
    Volt,
    Ampere,
    Watt,
    Ohm,
    Farad,
    Henry,
    Second,
    Hertz,
    Metre,
    Celsius,
    /// Stored as a fraction: `1%` is `0.01`.
    Percent,
    Usd,
    Gram,
    Joule,
    Byte,
    Degree,
    /// Thermal resistance.
    CelsiusPerWatt,
    Baud,
    Decibel,
    Newton,
    /// Of a torque, not of an energy.
    NewtonMetre,
    /// `rpm` and `deg/s` are read as this.
    RadianPerSecond,
    MetrePerSecond,
    KilogramSquareMetre,
    SquareMetre,
    NewtonPerMetre,
    NewtonMetrePerRadian,
    NewtonSecondPerMetre,
    /// Viscous friction of what turns: N m s/rad.
    NewtonMetreSecond,
    /// Light on a surface.
    Lux,
    /// The same over the time that a picture takes.
    LuxSecond,
}

impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::One => "",
            Unit::Volt => "V",
            Unit::Ampere => "A",
            Unit::Watt => "W",
            Unit::Ohm => "Ω",
            Unit::Farad => "F",
            Unit::Henry => "H",
            Unit::Second => "s",
            Unit::Hertz => "Hz",
            Unit::Metre => "m",
            Unit::Celsius => "C",
            Unit::Percent => "%",
            Unit::Usd => "USD",
            Unit::Gram => "g",
            Unit::Joule => "J",
            Unit::Byte => "B",
            Unit::Degree => "deg",
            Unit::CelsiusPerWatt => "C/W",
            Unit::Baud => "baud",
            Unit::Decibel => "dB",
            Unit::Newton => "N",
            Unit::NewtonMetre => "Nm",
            Unit::RadianPerSecond => "rad/s",
            Unit::MetrePerSecond => "m/s",
            Unit::KilogramSquareMetre => "kgm2",
            Unit::SquareMetre => "m2",
            Unit::NewtonPerMetre => "N/m",
            Unit::NewtonMetrePerRadian => "Nm/rad",
            Unit::NewtonSecondPerMetre => "Ns/m",
            Unit::NewtonMetreSecond => "Nms/rad",
            Unit::Lux => "lx",
            Unit::LuxSecond => "lxs",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Unit::One => "a plain number",
            Unit::Volt => "a voltage",
            Unit::Ampere => "a current",
            Unit::Watt => "a power",
            Unit::Ohm => "a resistance",
            Unit::Farad => "a capacitance",
            Unit::Henry => "an inductance",
            Unit::Second => "a time",
            Unit::Hertz => "a frequency",
            Unit::Metre => "a length",
            Unit::Celsius => "a temperature",
            Unit::Percent => "a percentage",
            Unit::Usd => "a price",
            Unit::Gram => "a mass",
            Unit::Joule => "an energy",
            Unit::Byte => "a size in bytes",
            Unit::Degree => "an angle",
            Unit::CelsiusPerWatt => "a thermal resistance",
            Unit::Baud => "a baud rate",
            Unit::Decibel => "a ratio in dB",
            Unit::Newton => "a force",
            Unit::NewtonMetre => "a torque",
            Unit::RadianPerSecond => "a speed of rotation",
            Unit::MetrePerSecond => "a speed",
            Unit::KilogramSquareMetre => "a moment of inertia",
            Unit::SquareMetre => "an area",
            Unit::NewtonPerMetre => "a stiffness in N/m",
            Unit::NewtonMetrePerRadian => "a stiffness in Nm/rad",
            Unit::NewtonSecondPerMetre => "a damping in Ns/m",
            Unit::NewtonMetreSecond => "a damping in Nms/rad",
            Unit::Lux => "a brightness in lx",
            Unit::LuxSecond => "light times time in lxs",
        }
    }

    /// Units written without SI prefixes.
    fn prefixless(self) -> bool {
        matches!(
            self,
            Unit::Celsius
                | Unit::Percent
                | Unit::Usd
                | Unit::Degree
                | Unit::CelsiusPerWatt
                | Unit::Baud
                | Unit::Decibel
                | Unit::RadianPerSecond
                | Unit::MetrePerSecond
                | Unit::KilogramSquareMetre
                | Unit::SquareMetre
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quantity {
    pub value: f64,
    pub unit: Unit,
}

impl Quantity {
    pub const fn new(value: f64, unit: Unit) -> Self {
        Quantity { value, unit }
    }

    /// Splits `10k`, `4.7uF`, `-20C`, `44mm` into value and unit. The number
    /// part must already have been separated from anything that follows.
    pub fn parse(text: &str) -> Result<Quantity, String> {
        let digits = number_len(text);
        if digits == 0 {
            return Err(format!("`{text}` does not start with a number"));
        }
        let value: f64 = text[..digits].parse().map_err(|_| format!("`{}` is not a number", &text[..digits]))?;
        let (scale, unit) = parse_suffix(&text[digits..]).ok_or_else(|| format!("`{}` is not a unit Nihilo knows", &text[digits..]))?;
        // Parse `<digits>e<exp>` instead of multiplying, so 4.7uF is exactly the
        // f64 closest to 4.7e-6 and compares equal to a catalog entry.
        let scaled = match scale {
            Scale::Pow10(0) => value,
            Scale::Pow10(p) if !text[..digits].contains(['e', 'E']) => format!("{}e{}", &text[..digits], p).parse().unwrap_or(value),
            Scale::Pow10(p) => value * 10f64.powi_(p),
            Scale::Factor(f) => value * f,
        };
        if !scaled.is_finite() {
            return Err(format!("`{text}` is too large"));
        }
        Ok(Quantity { value: scaled, unit })
    }
}

/// Length in bytes of the leading decimal number in `text`.
pub fn number_len(text: &str) -> usize {
    let b = text.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return 0;
    }
    if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
            j += 1;
        }
        let exp = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp {
            i = j;
        }
    }
    i
}

enum Scale {
    Pow10(i32),
    Factor(f64),
}

fn parse_suffix(s: &str) -> Option<(Scale, Unit)> {
    use Unit::*;
    let whole = match s {
        "" => (Scale::Pow10(0), One),
        "V" => (Scale::Pow10(0), Volt),
        "A" => (Scale::Pow10(0), Ampere),
        "W" => (Scale::Pow10(0), Watt),
        // Greek omega and the dedicated ohm sign look the same but are not.
        "\u{3a9}" | "\u{2126}" | "ohm" | "R" => (Scale::Pow10(0), Ohm),
        "F" => (Scale::Pow10(0), Farad),
        "H" => (Scale::Pow10(0), Henry),
        "s" => (Scale::Pow10(0), Second),
        "min" => (Scale::Factor(60.0), Second),
        "h" => (Scale::Factor(3600.0), Second),
        "Hz" => (Scale::Pow10(0), Hertz),
        "m" => (Scale::Pow10(0), Metre),
        "cm" => (Scale::Pow10(-2), Metre),
        "mil" => (Scale::Factor(25.4e-6), Metre),
        "in" => (Scale::Factor(25.4e-3), Metre),
        "C" | "°C" | "degC" => (Scale::Pow10(0), Celsius),
        "%" => (Scale::Pow10(-2), Percent),
        "USD" => (Scale::Pow10(0), Usd),
        "g" => (Scale::Pow10(0), Gram),
        "J" => (Scale::Pow10(0), Joule),
        "B" => (Scale::Pow10(0), Byte),
        "KiB" => (Scale::Factor(1024.0), Byte),
        "deg" | "°" => (Scale::Pow10(0), Degree),
        "rad" => (Scale::Factor(180.0 / std::f64::consts::PI), Degree),
        "N" => (Scale::Pow10(0), Newton),
        "Nm" => (Scale::Pow10(0), NewtonMetre),
        "rad/s" => (Scale::Pow10(0), RadianPerSecond),
        "deg/s" => (Scale::Factor(std::f64::consts::PI / 180.0), RadianPerSecond),
        "rpm" => (Scale::Factor(std::f64::consts::PI / 30.0), RadianPerSecond),
        "m/s" => (Scale::Pow10(0), MetrePerSecond),
        "mm/s" => (Scale::Pow10(-3), MetrePerSecond),
        "kgm2" => (Scale::Pow10(0), KilogramSquareMetre),
        "gcm2" => (Scale::Pow10(-7), KilogramSquareMetre),
        "mm2" => (Scale::Pow10(-6), SquareMetre),
        "cm2" => (Scale::Pow10(-4), SquareMetre),
        "N/m" => (Scale::Pow10(0), NewtonPerMetre),
        "N/mm" => (Scale::Pow10(3), NewtonPerMetre),
        "Nm/rad" => (Scale::Pow10(0), NewtonMetrePerRadian),
        "Nm/deg" => (Scale::Factor(180.0 / std::f64::consts::PI), NewtonMetrePerRadian),
        "Ns/m" => (Scale::Pow10(0), NewtonSecondPerMetre),
        "Nms/rad" => (Scale::Pow10(0), NewtonMetreSecond),
        "lx" => (Scale::Pow10(0), Lux),
        "lxs" => (Scale::Pow10(0), LuxSecond),
        "C/W" | "K/W" => (Scale::Pow10(0), CelsiusPerWatt),
        "baud" => (Scale::Pow10(0), Baud),
        "dB" => (Scale::Pow10(0), Decibel),
        _ => {
            let mut chars = s.chars();
            let exp = match chars.next()? {
                'p' => -12,
                'n' => -9,
                // Micro sign and Greek mu likewise.
                'u' | '\u{b5}' | '\u{3bc}' => -6,
                'm' => -3,
                'k' => 3,
                'M' => 6,
                'G' => 9,
                _ => return None,
            };
            let rest = chars.as_str();
            if rest.is_empty() {
                return Some((Scale::Pow10(exp), One));
            }
            let (inner, unit) = parse_suffix(rest)?;
            // Only plain, unscaled SI units take a prefix: no `kmm`, no `m%`.
            if !matches!(inner, Scale::Pow10(0)) || unit == One || unit.prefixless() {
                return None;
            }
            return Some((Scale::Pow10(exp), unit));
        }
    };
    Some(whole)
}

/// Rounds away binary noise and trailing zeros: at most four significant digits.
pub fn format_si(value: f64, unit: Unit) -> String {
    if value == 0.0 {
        return format!("0{}", unit.symbol());
    }
    if !value.is_finite() {
        return format!("{value}{}", unit.symbol());
    }
    if unit == Unit::Percent {
        return format!("{}%", trim(value * 100.0));
    }
    if unit.prefixless() {
        return format!("{}{}", trim(value), unit.symbol());
    }
    let (value, unit_text) = if unit == Unit::Metre {
        // Hardware people read millimetres, not metres.
        (value * 1e3, "mm")
    } else {
        (value, unit.symbol())
    };
    if unit == Unit::Metre {
        return format!("{}{unit_text}", trim(value));
    }
    let mag = value.abs();
    // It may name something, and a name needs all its digits: 4617. Where `k` says the same and is no longer, it stays: 2k.
    if unit == Unit::One && (1e3..1e6).contains(&mag) && value.fract() == 0.0 {
        let (whole, short) = (format!("{value}"), trim(value / 1e3));
        if short.len() >= whole.len() || format!("{short}e3").parse() != Ok(value) {
            return whole;
        }
    }
    let steps = [(1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "u"), (1e-9, "n"), (1e-12, "p")];
    for (scale, prefix) in steps {
        if mag >= scale * 0.99995 {
            return format!("{}{prefix}{unit_text}", trim(value / scale));
        }
    }
    // Less than any pico, such as what leaks through a model: three digits of it say as much as seventeen.
    let short = format!("{value:.2e}");
    let (digits, power) = short.split_once('e').unwrap_or((&short, "0"));
    format!("{}e{power}{unit_text}", digits.trim_end_matches('0').trim_end_matches('.'))
}

fn trim(v: f64) -> String {
    let mag = v.abs();
    let decimals = if mag >= 1000.0 {
        0
    } else if mag >= 100.0 {
        1
    } else if mag >= 10.0 {
        2
    } else {
        3
    };
    // What is rounded to nothing has no sign.
    let s = format!("{:.decimals$}", if v.abs() < 0.0005 { 0.0 } else { v });
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&format_si(self.value, self.unit))
    }
}

/// Closed interval in SI units. An end left open in source (`..300ns`) is
/// infinite here and `null` in JSON, which has no infinity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Range {
    #[serde(deserialize_with = "open_min", serialize_with = "finite")]
    pub min: f64,
    #[serde(deserialize_with = "open_max", serialize_with = "finite")]
    pub max: f64,
}

fn finite<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.is_finite() { s.serialize_some(v) } else { s.serialize_none() }
}
fn open_min<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or(f64::NEG_INFINITY))
}
fn open_max<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or(f64::INFINITY))
}

impl Range {
    pub const fn new(min: f64, max: f64) -> Self {
        Range { min, max }
    }
    pub fn contains(&self, v: f64) -> bool {
        v >= self.min && v <= self.max
    }
    pub fn mid(&self) -> f64 {
        0.5 * (self.min + self.max)
    }
    /// What lies at this share of the way from the low end to the high one. The ends are met to the last digit, which a sum does
    /// not do: 5 mm and the way from there to 14 mm are 14.000000000000002 mm.
    pub fn at(&self, share: f64) -> f64 {
        if share >= 1.0 { self.max } else { (self.min + (self.max - self.min) * share).min(self.max) }
    }
    /// As it would be written in source.
    pub fn show(&self, unit: Unit) -> String {
        let end = |v: f64| if v.is_finite() { format_si(v, unit) } else { String::new() };
        format!("{}..{}", end(self.min), end(self.max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> (f64, Unit) {
        let q = Quantity::parse(s).unwrap();
        (q.value, q.unit)
    }

    #[test]
    fn nothing_has_no_sign() {
        assert_eq!(format_si(-0.0, Unit::Volt), "0V");
        assert_eq!(format_si(-1e-6, Unit::Celsius), "0C");
        assert_eq!(format_si(-1e-9, Unit::Metre), "0mm");
        assert_eq!(format_si(-6e-4, Unit::Celsius), "-0.001C");
        assert_eq!(format_si(-1e-3, Unit::Volt), "-1mV");
    }

    #[test]
    fn less_than_a_pico_is_short_as_well() {
        for (value, text) in [(4.8401882700245736e-20, "4.84e-20A"), (-5e-13, "-5e-13A"), (2.5e-14, "2.5e-14A"), (3e-12, "3pA")] {
            assert_eq!(format_si(value, Unit::Ampere), text);
        }
    }

    /// Such as that of a vendor of USB devices.
    #[test]
    fn a_plain_number_that_may_be_a_name_keeps_its_digits() {
        for (value, text) in [(4617.0, "4617"), (22336.0, "22336"), (-65535.0, "-65535"), (999.0, "999")] {
            assert_eq!(format_si(value, Unit::One), text);
        }
        // As attacks are called: `stimulus fork.gap at 2k`.
        for (value, text) in [(2000.0, "2k"), (1500.0, "1.5k"), (-36e3, "-36k"), (100e3, "100k"), (36250.0, "36250")] {
            assert_eq!(format_si(value, Unit::One), text);
        }
        assert_eq!((&format_si(2.5e6, Unit::One)[..], &format_si(4617.0, Unit::Ohm)[..]), ("2.5M", "4.617k\u{3a9}"));
    }

    #[test]
    fn parses_prefixes_and_units() {
        assert_eq!(q("10k"), (10e3, Unit::One));
        assert_eq!(q("4.7uF"), (4.7e-6, Unit::Farad));
        assert_eq!(q("4.7µF"), (4.7e-6, Unit::Farad));
        assert_eq!(q("5.1kΩ"), (5.1e3, Unit::Ohm));
        assert_eq!(q("-20C"), (-20.0, Unit::Celsius));
        assert_eq!(q("44mm"), (0.044, Unit::Metre));
        assert_eq!(q("5m"), (5.0, Unit::Metre));
        assert_eq!(q("1%"), (0.01, Unit::Percent));
        assert_eq!(q("48MHz"), (48e6, Unit::Hertz));
        assert_eq!(q("246C/W"), (246.0, Unit::CelsiusPerWatt));
        assert_eq!(q("1e-3"), (1e-3, Unit::One));
        assert_eq!(q("16KiB"), (16384.0, Unit::Byte));
    }

    #[test]
    fn rejects_nonsense() {
        for bad in ["10kmm", "3Vx", "5mC", "V", "1kUSD"] {
            assert!(Quantity::parse(bad).is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn number_stops_before_a_range() {
        assert_eq!(number_len("1..5"), 1);
        assert_eq!(number_len("1.08V..3.6V"), 4);
        assert_eq!(number_len("1e"), 1);
    }

    #[test]
    fn open_ranges_survive_json() {
        for r in [Range::new(f64::NEG_INFINITY, 3e-7), Range::new(1e-3, f64::INFINITY), Range::new(3.2, 3.4)] {
            let text = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Range>(&text).unwrap(), r, "{text}");
        }
        assert_eq!(Range::new(f64::NEG_INFINITY, 3e-7).show(Unit::Second), "..300ns");
    }

    #[test]
    fn the_ends_of_a_range_are_met() {
        assert_eq!(Range::new(5e-3, 14e-3).at(1.0), 14e-3);
        for (low, high) in (0..60).flat_map(|low| (low + 1..200).map(move |high| (f64::from(low), f64::from(high)))) {
            for unit in [1.0, 1e-3, 1e-6] {
                let r = Range::new(low * unit, high * unit);
                assert_eq!((r.at(0.0), r.at(1.0)), (r.min, r.max));
                assert!([0.1, 0.5, 0.7, 1.0 - f64::EPSILON].iter().all(|share| r.contains(r.at(*share))), "{r:?}");
            }
        }
    }

    #[test]
    fn displays_readably() {
        assert_eq!(Quantity::new(4.7e-6, Unit::Farad).to_string(), "4.7uF");
        assert_eq!(Quantity::new(0.044, Unit::Metre).to_string(), "44mm");
        assert_eq!(Quantity::new(3300.0, Unit::Ohm).to_string(), "3.3kΩ");
        assert_eq!(Quantity::new(0.01, Unit::Percent).to_string(), "1%");
        assert_eq!(Quantity::new(1000.0, Unit::Ohm).to_string(), "1kΩ");
        assert_eq!(Quantity::new(-0.25, Unit::Volt).to_string(), "-250mV");
    }
}
