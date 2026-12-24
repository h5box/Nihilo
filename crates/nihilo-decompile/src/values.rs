//! Values as people write them into lists: `4k7`, `0.1uF 50V`, `10K 1%`.

use nihilo_ir::math::Exact as _;
use nihilo_ir::{PartClass, Quantity, Unit, format_si};

/// What stands for a link of 0 ohm, which no model takes: an estimate, the most that makers allow theirs.
pub const LINK_OHM: f64 = 0.05;

/// The first number with a prefix in a text, whatever its unit.
pub fn loose(text: &str) -> Option<f64> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | '_' | '(' | ')')).find_map(number)
}

/// As [`loose`], but only if nothing in the text speaks against the unit of the
/// class. The whole text must be understood: `10k NTC` is no plain resistor.
pub fn of_class(text: &str, class: PartClass) -> Option<Read> {
    let own = match class {
        PartClass::Resistor => Unit::Ohm,
        PartClass::Capacitor => Unit::Farad,
        PartClass::Inductor => Unit::Henry,
        _ => return None,
    };
    let mut read = Read::default();
    let pieces = text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '_' | '(' | ')')).filter(|w| !is_power(w));
    for w in pieces.flat_map(|w| w.split('/')).filter(|w| !w.is_empty()) {
        let lower = w.to_ascii_lowercase();
        if let Some(percent) = lower.strip_suffix('%') {
            read.tolerance = Some(percent.trim_start_matches(['±', '+', '-']).parse::<f64>().ok()? / 100.0);
        } else if let Some(volts) = lower.strip_suffix('v').or_else(|| lower.strip_suffix("vdc")).and_then(|v| v.parse().ok()) {
            read.volts = Some(volts);
        } else if matches!(lower.as_str(), "x7r" | "x5r" | "np0" | "npo" | "c0g" | "cog" | "x7s" | "x6s" | "y5v") || is_size(&lower) {
        } else if read.value.is_none() {
            let (value, unit) = with_unit(w)?;
            if unit.is_some_and(|u| u != own) {
                return None;
            }
            // Plain numbers are ohms, picofarads and nothing for coils.
            let plain = unit.is_none() && !w.contains(|c: char| c.is_ascii_alphabetic());
            read.value = match own {
                Unit::Farad if plain => with_unit(&format!("{w}p")).map(|(v, _)| v),
                Unit::Henry if plain => None,
                _ => Some(value),
            };
        } else {
            return None;
        }
    }
    // A link has no resistance; no capacitor has no capacity.
    let is_real = |v: f64| v > 0.0 || own == Unit::Ohm;
    read.value.is_some_and(is_real).then_some(read)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Read {
    pub value: Option<f64>,
    pub tolerance: Option<f64>,
    pub volts: Option<f64>,
}

/// Whether a value names a product, such as `TDA8501` or `AV9173`, and not a size or a purpose.
pub fn is_product(text: &str) -> bool {
    let word = text.split_whitespace().next().unwrap_or_default();
    let count = |of: fn(&char) -> bool| word.chars().filter(of).count();
    let whole = word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '/' | '.' | '+'));
    whole
        && count(char::is_ascii_digit) >= 3
        && count(char::is_ascii_alphabetic) >= 2
        && word.starts_with(|c: char| c.is_ascii_alphabetic())
}

pub fn equal(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 * a.abs().max(b.abs())
}

const SIZES: [&str; 10] = ["01005", "0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512"];

fn is_size(word: &str) -> bool {
    SIZES.contains(&word)
}

/// The same sizes in tenths of a millimetre, as some programs name them. The smallest
/// share their names with larger ones in inches.
const METRIC: [(&str, &str); 8] = [
    ("1005", "0402"),
    ("1608", "0603"),
    ("2012", "0805"),
    ("3216", "1206"),
    ("3225", "1210"),
    ("4532", "1812"),
    ("5025", "2010"),
    ("6332", "2512"),
];

/// `0603` in `R_0603_1608Metric`, `C0603` and `1608_C`
pub fn size_code(footprint: &str) -> Option<&'static str> {
    let has = |code: &str| footprint.split(|c: char| !c.is_ascii_digit()).any(|w| w == code);
    let metric = || METRIC.into_iter().find(|(m, _)| has(m)).map(|(_, code)| code);
    SIZES.into_iter().find(|s| has(s)).or_else(metric)
}

/// A value as a person writes it into a source: `4.7k`, `100nF`.
pub fn written(value: f64, class: PartClass) -> String {
    let unit = match class {
        PartClass::Resistor => Unit::Ohm,
        PartClass::Capacitor => Unit::Farad,
        _ => Unit::Henry,
    };
    let text = format_si(value, unit);
    let text = match text.strip_suffix('Ω') {
        // `100m` alone would be metres.
        Some(short) if !short.ends_with('m') => short.to_string(),
        Some(short) => format!("{short}ohm"),
        None => text,
    };
    let exact = |t: &str| Quantity::parse(t).is_ok_and(|q| equal(q.value, value));
    if exact(&text) { text } else { format!("{value:e}{}", unit.symbol().replace('Ω', "ohm")) }
}

/// `1/4W`, `100mW`
fn is_power(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    word.strip_suffix("mw")
        .or_else(|| word.strip_suffix('w'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'/')))
}

fn number(word: &str) -> Option<f64> {
    with_unit(word).map(|(v, _)| v)
}

/// `4k7`, `4.7k`, `4.7kohm`, `100nF`, `2u2`, `0R1`, `1M`, `47`
fn with_unit(word: &str) -> Option<(f64, Option<Unit>)> {
    let word = word.trim().replace(['µ', 'μ'], "u").replace(['Ω', '\u{3a9}'], "R");
    let mut chars = word.char_indices();
    let end = chars.find(|(_, c)| !(c.is_ascii_digit() || *c == '.')).map_or(word.len(), |(i, _)| i);
    let digits: &str = &word[..end];
    let rest = &word[end..];
    if digits.is_empty() || digits == "." {
        return None;
    }
    // A letter in the place of the point: `4k7`, `2R2`.
    let letter = rest.chars().next();
    let after: &str = letter.map_or("", |c| &rest[c.len_utf8()..]);
    let tail = after.bytes().take_while(u8::is_ascii_digit).count();
    let (number, suffix) = if tail > 0 && !digits.contains('.') {
        (format!("{digits}.{}", &after[..tail]), format!("{}{}", letter?, &after[tail..]))
    } else {
        (digits.to_string(), rest.to_string())
    };
    let value: f64 = number.parse().ok()?;
    let units = [("ohms", Unit::Ohm), ("ohm", Unit::Ohm), ("r", Unit::Ohm), ("f", Unit::Farad), ("h", Unit::Henry)];
    let lower = suffix.to_ascii_lowercase();
    let (prefix, unit) =
        units.iter().find_map(|(s, u)| Some((&suffix[..lower.strip_suffix(s)?.len()], Some(*u)))).unwrap_or((&suffix, None));
    let scale: f64 = match prefix {
        "" => 1.0,
        "p" | "P" => 1e-12,
        "n" | "N" => 1e-9,
        "u" | "U" => 1e-6,
        "m" => 1e-3,
        "k" | "K" => 1e3,
        "M" | "Meg" | "MEG" | "meg" => 1e6,
        "G" => 1e9,
        _ => return None,
    };
    // Written out in decimal, so that 4.7u is the number closest to 4.7e-6.
    let exact = format!("{number}e{}", scale.log10_().round() as i32).parse().unwrap_or(value * scale);
    Some((exact, unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_and_purposes() {
        for product in ["TDA8501", "AV9173", "CH32V003F4P6"] {
            assert!(is_product(product), "{product}");
        }
        for other in ["USB", "RESET", "100nF", "4k7", "10K 1%", "Conn_01x04", "28.8MHz", "0"] {
            assert!(!is_product(other), "{other}");
        }
    }

    #[test]
    fn written_as_people_do() {
        for (v, class, text) in [
            (4700.0, PartClass::Resistor, "4.7k"),
            (330.0, PartClass::Resistor, "330"),
            (0.1, PartClass::Resistor, "100mohm"),
            (1e6, PartClass::Resistor, "1M"),
            (1e-7, PartClass::Capacitor, "100nF"),
            (4.7e-6, PartClass::Capacitor, "4.7uF"),
            (1e-5, PartClass::Inductor, "10uH"),
        ] {
            assert_eq!(written(v, class), text);
        }
    }

    #[test]
    fn sizes_in_names() {
        assert_eq!(size_code("R_0603_1608Metric"), Some("0603"));
        assert_eq!(size_code("C0805"), Some("0805"));
        assert_eq!((size_code("1005_C"), size_code("C_1608")), (Some("0402"), Some("0603")));
        assert_eq!(size_code("TSSOP-20"), None);
    }

    #[test]
    fn values() {
        let r = |t: &str| of_class(t, PartClass::Resistor).and_then(|v| v.value);
        let c = |t: &str| of_class(t, PartClass::Capacitor).and_then(|v| v.value);
        for (text, value) in [
            ("4k7", 4700.0),
            ("4.7K", 4700.0),
            ("4.7kohm", 4700.0),
            ("10K 1%", 10000.0),
            ("1K_1%", 1000.0),
            ("0R1", 0.1),
            ("0", 0.0),
            ("330", 330.0),
            ("330R", 330.0),
            ("1M", 1e6),
            ("2.2MΩ", 2.2e6),
            ("100R 1/4W", 100.0),
            ("5.1kΩ ±1%", 5100.0),
        ] {
            assert_eq!(r(text), Some(value), "{text}");
        }
        for (text, value) in [
            ("100nF", 1e-7),
            ("0.1uF 50V X7R 0603", 1e-7),
            ("4u7", 4.7e-6),
            ("10µF/25V", 1e-5),
            ("22", 2.2e-11),
            ("47p", 4.7e-11),
            ("1nF_50V", 1e-9),
        ] {
            assert_eq!(c(text), Some(value), "{text}");
        }
        assert_eq!((c("0"), c("0pF")), (None, None));
        assert_eq!(of_class("1uF 10V", PartClass::Capacitor).unwrap().volts, Some(10.0));
        assert_eq!(of_class("4.7uH", PartClass::Inductor).unwrap().value, Some(4.7e-6));
        for text in ["100nF", "10k NTC", "LM358", "", "DNP", "ferrite", "10k 20k", "1..5"] {
            assert_eq!(r(text), None, "{text}");
        }
        assert_eq!(loose("CP2102"), None);
        assert_eq!(loose("100nF 50V"), Some(1e-7));
    }
}
