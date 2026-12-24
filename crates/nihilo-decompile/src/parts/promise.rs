//! What a list and the names on it tell about the pads of a part.

use super::own;
use super::set::Set;
use crate::tables::Listed;
use nihilo_ir::PartClass;

/// Points against a number of pads that is far from what the list says.
const PROMISE: f64 = 40.0;

/// How many pads a part should have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Promise {
    pub pads: usize,
    /// The list or the name of the footprint says so, and not only the kind of part.
    pub sure: bool,
    /// It may have one more, which takes the heat and which not every name counts.
    heat: bool,
    /// What each missing pad costs.
    missing: f64,
}

/// Points for each pad that a part lacks to work, or only usually has.
const NEEDED: f64 = 12.0;
const USUAL: f64 = 4.0;

impl Promise {
    pub fn kept(self, pads: usize) -> bool {
        pads == self.pads || self.heat && pads == self.pads + 1
    }

    /// What it costs to have another number of pads.
    pub fn broken(self, pads: usize) -> f64 {
        if self.kept(pads) {
            return 0.0;
        }
        let more = if self.sure { 8.0 } else { 3.0 };
        let off = pads as f64 - self.pads as f64;
        (if off < 0.0 { self.missing } else { more } * off.abs()).min(PROMISE)
    }

    /// The largest number of pads that costs no more than a limit.
    pub fn most(self, limit: f64) -> usize {
        (self.pads..Set::SIZE).take_while(|n| self.broken(*n) <= limit).last().unwrap_or(self.pads)
    }
}

pub fn promise(l: &Listed) -> Option<Promise> {
    let name = l.footprint.to_ascii_uppercase();
    if let Some(pads) = l.pads.or_else(|| in_name(&name)) {
        return Some(Promise { pads, sure: true, heat: is_flat(&name), missing: NEEDED });
    }
    // `HDR-TH_4P-P2.54-V-M`; sockets may have pads that only hold them as well.
    let poles = name.split(['_', '-', ' ']).find_map(|w| w.strip_suffix('P')?.parse::<usize>().ok());
    if let Some(pads) = poles.filter(|n| (1..=200).contains(n)) {
        return Some(Promise { pads, sure: false, heat: false, missing: NEEDED });
    }
    let class = own::class(&l.designator);
    let two_ended = matches!(class, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Diode | PartClass::Led);
    // Names with two distances are for parts of several sizes.
    if two_ended && pitches(l).count() == 1 {
        return Some(Promise { pads: 2, sure: true, heat: false, missing: NEEDED });
    }
    let letters = l.designator.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    const TWO: [&str; 11] = ["SOD-", "SOD1", "DO-", "SMA", "SMB", "SMC", "MELF", "CRYSTAL", "XTAL", "HC18", "HC49"];
    let two = TWO.iter().any(|p| name.contains(p));
    let pads = match class {
        PartClass::Resistor if matches!(letters, "RV" | "VR" | "RP") => 3,
        _ if two_ended => 2,
        PartClass::TestPoint => 1,
        PartClass::Transistor => 3,
        // Two for each contact, so that it holds.
        PartClass::Switch => return Some(Promise { pads: 4, sure: false, heat: false, missing: USUAL }),
        _ if two || crate::values::size_code(&l.footprint).is_some() => 2,
        _ => return None,
    };
    Some(Promise { pads, sure: false, heat: false, missing: NEEDED })
}

/// A chip without leads, most of which have a pad below.
fn is_flat(name: &str) -> bool {
    ["QFN", "QFPN", "DFN", "SON"].iter().any(|p| name.contains(p)) && !name.contains("EP")
}

/// Pads that the name of a footprint tells: `SOIC-8`, `SSOP28`, `SOT-23-5`,
/// `PinHeader_2x05`. None where it does not say.
fn in_name(name: &str) -> Option<usize> {
    let number = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<usize>().ok();
    // 2x05, 1X4
    for (i, _) in name.match_indices('X') {
        let before: String = name[..i].chars().rev().take_while(char::is_ascii_digit).collect::<String>().chars().rev().collect();
        let after = &name[i + 1..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let is_size = after[digits..].starts_with("MM");
        let decimal = after[digits..].starts_with('.') || name[..i - before.len()].ends_with('.');
        if let (Ok(rows @ 1..=3), Some(n @ 1..=80)) = (before.parse::<usize>(), number(after))
            && !decimal
            && !is_size
            && !name[..i - before.len()].ends_with(|c: char| c.is_ascii_alphanumeric())
        {
            return Some(rows * n);
        }
    }
    const PACKAGES: [&str; 19] = [
        "SOP", "SOIC", "SO", "SOL", "QFP", "QFN", "QFPN", "DFN", "SON", "DIP", "DIL", "SIP", "SOJ", "PLCC", "SOT-353", "SOT-363", "SC-70",
        "TO-220", "TO-92",
    ];
    for p in PACKAGES {
        for (i, _) in name.match_indices(p) {
            let rest = &name[i + p.len()..];
            let rest = rest.strip_prefix('-').unwrap_or(rest);
            if let Some(n @ 2..=300) = number(rest) {
                // A thermal pad has a number of its own.
                return Some(n + usize::from(rest.contains("-1EP") || rest.contains("-EP")));
            }
        }
    }
    for p in ["SOT-23", "SOT23", "SOT-323", "SC-70"] {
        if let Some((_, rest)) = name.split_once(p) {
            return Some(rest.strip_prefix('-').and_then(number).filter(|n| (3..=8).contains(n)).unwrap_or(3));
        }
    }
    const SMALL: [(&str, usize); 10] = [
        ("SOT-523", 3),
        ("SOT-416", 3),
        ("SOT-723", 3),
        ("SC-75", 3),
        ("SC-89", 3),
        ("SOT-553", 5),
        ("SOT-563", 6),
        ("SOT-666", 6),
        ("SOT-223", 4),
        ("SOT-343", 4),
    ];
    SMALL.iter().find(|(p, _)| name.contains(p)).map(|(_, n)| *n)
}

/// Distances between pads that the name of a footprint tells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Distances {
    /// From a pad to the next.
    pub pitch: Option<f64>,
    /// From a row to the other.
    pub rows: Option<f64>,
}

/// Names of footprints in KiCad, such as `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal`
/// and `DIP-8_W7.62mm`, and in EasyEDA, such as `SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL`.
pub fn distances(l: &Listed) -> Distances {
    let rows = words(l).find_map(|w| w.strip_prefix('W')?.strip_suffix("mm")?.parse::<f64>().ok());
    match rows.filter(|_| l.footprint.starts_with("DIP-")) {
        Some(rows) => Distances { pitch: Some(2.54), rows: Some(rows) },
        None => Distances { pitch: pitches(l).next(), rows: None },
    }
}

/// Between the middles of the two pads of chips and of diodes: from, to.
const CHIPS: [(&str, f64, f64); 9] = [
    ("0201", 0.45, 0.8),
    ("0402", 0.8, 1.3),
    ("0603", 1.3, 1.95),
    ("0805", 1.7, 2.45),
    ("1206", 2.6, 3.6),
    ("1210", 2.6, 3.6),
    ("1812", 3.9, 5.0),
    ("2010", 4.3, 5.4),
    ("2512", 5.6, 6.9),
];
const DIODES: [(&str, f64, f64); 6] =
    [("SOD-123", 3.0, 3.9), ("SOD-323", 2.0, 2.9), ("SOD-523", 1.2, 1.8), ("SMA", 3.8, 5.2), ("SMB", 4.0, 5.4), ("SMC", 6.2, 7.6)];

/// What the name of a footprint says about the two pads of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    /// Smallest and largest distance between their middles.
    pub from: f64,
    pub to: f64,
    /// The pads of a chip are not longer than wide, seen from one to the other.
    pub chip: bool,
    /// The body, along the line from pad to pad and across it.
    pub body: Option<(f64, f64)>,
}

/// Two rows of pins, 2.54 mm from one to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    pub pins: usize,
    /// From one row to the other, where the name tells.
    pub across: Option<f64>,
}

/// What the name of a footprint says about places of pads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Two(Apart),
    Rows(Rows),
}

pub fn pattern(l: &Listed) -> Option<Pattern> {
    rows(l).map(Pattern::Rows).or_else(|| apart(l).map(Pattern::Two))
}

/// `DIP-8_W7.62mm`, `DIL14`
fn rows(l: &Listed) -> Option<Rows> {
    let name = l.footprint.to_ascii_uppercase();
    let is_one = ["DIP", "DIL", "PDIP", "CDIP"].iter().any(|p| name.starts_with(p)) && !name.contains("SMD");
    let pins = in_name(&name).filter(|n| is_one && n.is_multiple_of(2) && (4..=64).contains(n))?;
    let across = words(l).find_map(|w| w.strip_prefix('W')?.strip_suffix("mm")?.parse().ok());
    Some(Rows { pins, across })
}

fn apart(l: &Listed) -> Option<Apart> {
    let name = l.footprint.to_ascii_uppercase();
    if promise(l)?.pads != 2 || name.contains("ARRAY") || name.contains("NETWORK") {
        return None;
    }
    let body = body(l);
    let exactly = |pitch: f64| Some(Apart { from: pitch - 0.06, to: pitch + 0.06, chip: false, body });
    let mut pitches = pitches(l);
    if let (Some(pitch), None) = (pitches.next(), pitches.next()) {
        return exactly(pitch);
    }
    // All of these have leads of one pitch.
    if name.starts_with("LED") && ["D3.0MM", "D5.0MM", "3MM", "5MM"].iter().any(|d| name.split(['_', '-', ' ']).any(|w| w == *d)) {
        return exactly(2.54);
    }
    let of = |known: &[(&str, f64, f64)], is: &dyn Fn(&str) -> bool| known.iter().find(|k| is(k.0)).map(|k| (k.1, k.2));
    let code = crate::values::size_code(&name);
    if let Some((from, to)) = of(&CHIPS, &|size| code == Some(size)) {
        return Some(Apart { from, to, chip: true, body: None });
    }
    let word = |shape: &str| name.split(['_', ' ', ',']).any(|w| w.trim_start_matches("D-").starts_with(shape));
    of(&DIODES, &word).map(|(from, to)| Apart { from, to, chip: false, body: None })
}

/// `L6.3mm_D2.5mm` of a resistor, `D10.0mm` of a can, `D4.7mm_W2.5mm` of a disc.
fn body(l: &Listed) -> Option<(f64, f64)> {
    let size = |letter: char| words(l).find_map(|w| w.strip_prefix(letter)?.strip_suffix("mm")?.parse::<f64>().ok());
    let (long, wide, round) = (size('L'), size('W'), size('D'));
    long.or(round).zip(wide.or(round)).filter(|(a, b)| (0.2..80.0).contains(a) && (0.2..80.0).contains(b))
}

fn pitches(l: &Listed) -> impl Iterator<Item = f64> {
    let number = |w: &str| {
        let w = w.strip_prefix('P')?;
        w.strip_suffix("mm").or(Some(w).filter(|w| w.contains('.')))?.parse::<f64>().ok()
    };
    words(l).filter_map(number).filter(|p| (0.2..60.0).contains(p))
}

fn words(l: &Listed) -> impl Iterator<Item = &str> {
    l.footprint.split(['_', '-', ' '])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_distances() {
        let of = |footprint: &str| distances(&Listed { footprint: footprint.into(), ..Default::default() });
        let p = |footprint: &str| of(footprint).pitch;
        assert_eq!(p("R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"), Some(10.16));
        assert_eq!(p("SOIC-8_3.9x4.9mm_P1.27mm"), Some(1.27));
        assert_eq!(p("SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL"), Some(1.27));
        assert_eq!((p("PLCC-44"), p("Conn_P2"), p("C_Rect_L7.0mm_W2.5mm")), (None, None, None));
        assert_eq!(of("DIP-28_W15.24mm_Socket"), Distances { pitch: Some(2.54), rows: Some(15.24) });
    }

    #[test]
    fn two_pads_and_their_distance() {
        let of = |designator: &str, footprint: &str| {
            apart(&Listed { designator: designator.into(), footprint: footprint.into(), ..Default::default() })
        };
        let holds = |designator: &str, footprint: &str, far: f64| of(designator, footprint).is_some_and(|a| a.from < far && far < a.to);
        // As KiCad draws them.
        for (designator, footprint, far) in [
            ("R1", "R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal", 10.16),
            ("C1", "C_0402_1005Metric", 0.96),
            ("C1", "1005_C", 1.0),
            ("C2", "C_0603_1608Metric", 1.55),
            ("L2", "L_0805_2012Metric", 2.125),
            ("R7", "R_1206_3216Metric", 2.925),
            ("D1", "D_SOD-123", 3.3),
            ("D2", "D_SMA", 4.0),
        ] {
            assert!(holds(designator, footprint, far), "{footprint}: {:?}", of(designator, footprint));
        }
        assert!(!holds("R1", "R_0603_1608Metric", 0.96) && !holds("R1", "R_Axial_P10.16mm", 10.0));
        for (designator, footprint) in [("RN1", "R_Array_Convex_4x0603"), ("U1", "SOIC-8_P1.27mm"), ("R1", ""), ("D1", "LED_Odd")] {
            assert_eq!(of(designator, footprint), None, "{footprint}");
        }
        assert!(holds("D1", "LED_D5.0mm", 2.54));
        let body = |footprint: &str| of("C1", footprint).and_then(|a| a.body);
        assert_eq!(body("CP_Axial_L18.0mm_D6.5mm_P25.00mm_Horizontal"), Some((18.0, 6.5)));
        assert_eq!(body("C_Disc_D4.7mm_W2.5mm_P5.00mm"), Some((4.7, 2.5)));
        assert_eq!(body("CP_Radial_D10.0mm_P5.00mm"), Some((10.0, 10.0)));
        assert_eq!(body("CP_P5.00mm"), None);
    }

    #[test]
    fn two_rows_of_pins() {
        let of = |footprint: &str| rows(&Listed { designator: "U1".into(), footprint: footprint.into(), ..Default::default() });
        assert_eq!(of("DIP-8_W7.62mm_LongPads"), Some(Rows { pins: 8, across: Some(7.62) }));
        assert_eq!((of("DIL14"), of("DIP-40")), (Some(Rows { pins: 14, across: None }), Some(Rows { pins: 40, across: None })));
        for none in ["SOIC-8_P1.27mm", "DIP-16_W7.62mm_SMD", "DIPSWITCH", "PinHeader_2x05_P2.54mm"] {
            assert_eq!(of(none), None, "{none}");
        }
    }

    #[test]
    fn names_promise_pads() {
        for (name, n) in [
            ("SOIC-8_3.9x4.9mm_P1.27mm", Some(8)),
            ("TSSOP-20_4.4x6.5mm_P0.65mm", Some(20)),
            ("HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm", Some(17)),
            ("QFN-20-1EP_4x4mm_P0.5mm", Some(21)),
            ("QFN-20_L4.0-W4.0-P0.50-BL-EP", Some(21)),
            ("UFQFPN-48_7X7X0P55MM", Some(48)),
            ("SOL-28", Some(28)),
            ("SOT-523", Some(3)),
            ("SOT-563", Some(6)),
            ("SO16", Some(16)),
            ("PinHeader_2x05_P2.54mm_Vertical", Some(10)),
            ("PinHeader_1x04_P2.54mm_Vertical", Some(4)),
            ("SOT-23-5", Some(5)),
            ("SOT-23", Some(3)),
            ("SOT-23_MOS_REFL", Some(3)),
            ("DIP-16_W7.62mm", Some(16)),
            ("R_Array_SIP9", Some(9)),
            ("TO-220-3_Vertical", Some(3)),
            ("USB_C_Receptacle", None),
            ("RJ45_8.5x12mm", None),
            ("SOD-123", None),
            ("R_0603_1608Metric", None),
        ] {
            assert_eq!(in_name(&name.to_ascii_uppercase()), n, "{name}");
        }
        let of = |designator: &str, footprint: &str, pads| {
            promise(&Listed { designator: designator.into(), footprint: footprint.into(), pads, ..Default::default() })
        };
        let sure = |pads| Some(Promise { pads, sure: true, heat: false, missing: NEEDED });
        let likely = |pads| Some(Promise { pads, sure: false, heat: false, missing: NEEDED });
        assert_eq!((of("C3", "CP_Radial_D8.0mm_P3.80mm", None), of("C3", "C_0603", None)), (sure(2), likely(2)));
        assert_eq!(of("C3", "CP_Radial_D10.0mm_P5.00mm_P7.50mm", None), likely(2));
        assert_eq!((of("Q3", "Odd", None), of("RV12", "Trimmer", None)), (likely(3), likely(3)));
        assert_eq!((of("D3", "SOT-23", None), of("H1", "HDR-TH_4P-P2.54-V-M", None)), (sure(3), likely(4)));
        assert_eq!((of("X1", "Crystal_HC18-U_Horizontal", None), of("R1", "", Some(8))), (likely(2), sure(8)));
        let flat = |footprint: &str, n| of("U1", footprint, None).map(|p| p.broken(n));
        assert_eq!((flat("QFN-16_3x3mm", 17), flat("QFN-16_3x3mm", 18)), (Some(0.0), Some(16.0)));
        assert_eq!((flat("QFN-16-1EP_3x3mm", 18), flat("SOIC-8", 9)), (Some(8.0), Some(8.0)));
        assert_eq!(of("SW1", "SW_PUSH_6mm_H4.3mm", None).map(|p| (p.pads, p.sure, p.broken(2))), Some((4, false, 8.0)));
        assert_eq!(of("J1", "USB_C_Receptacle", None), None);
    }
}
