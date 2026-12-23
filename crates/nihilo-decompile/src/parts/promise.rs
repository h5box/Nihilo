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
}

impl Promise {
    /// What it costs to have another number of pads.
    pub fn broken(self, pads: usize) -> f64 {
        let off = pads as f64 - self.pads as f64;
        let each = if self.sure { 8.0 } else { 3.0 };
        // Parts with more pads than usual are more likely than those with fewer.
        (if off < 0.0 { 12.0 } else { each } * off.abs()).min(PROMISE)
    }

    /// The largest number of pads that costs no more than a limit.
    pub fn most(self, limit: f64) -> usize {
        (self.pads..Set::SIZE).take_while(|n| self.broken(*n) <= limit).last().unwrap_or(self.pads)
    }
}

pub fn promise(l: &Listed) -> Option<Promise> {
    let name = l.footprint.to_ascii_uppercase();
    if let Some(pads) = l.pads.or_else(|| in_name(&name)) {
        return Some(Promise { pads, sure: true });
    }
    // `HDR-TH_4P-P2.54-V-M`; sockets may have pads that only hold them as well.
    let poles = name.split(['_', '-', ' ']).find_map(|w| w.strip_suffix('P')?.parse::<usize>().ok());
    if let Some(pads) = poles.filter(|n| (1..=200).contains(n)) {
        return Some(Promise { pads, sure: false });
    }
    let letters = l.designator.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    const TWO: [&str; 11] = ["SOD-", "SOD1", "DO-", "SMA", "SMB", "SMC", "MELF", "CRYSTAL", "XTAL", "HC18", "HC49"];
    let two = TWO.iter().any(|p| name.contains(p));
    let pads = match own::class(&l.designator) {
        PartClass::Resistor if matches!(letters, "RV" | "VR" | "RP") => 3,
        PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Diode | PartClass::Led => 2,
        PartClass::TestPoint => 1,
        PartClass::Transistor => 3,
        _ if two || crate::values::size_code(&l.footprint).is_some() => 2,
        _ => return None,
    };
    Some(Promise { pads, sure: false })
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
        let decimal = after[digits..].starts_with('.') || name[..i - before.len()].ends_with('.');
        if let (Ok(rows @ 1..=3), Some(n @ 1..=80)) = (before.parse::<usize>(), number(after))
            && !decimal
            && !name[..i - before.len()].ends_with(|c: char| c.is_ascii_alphanumeric())
        {
            return Some(rows * n);
        }
    }
    const PACKAGES: [&str; 17] = [
        "SOP", "SOIC", "SO", "SOL", "QFP", "QFN", "DFN", "SON", "DIP", "SIP", "SOJ", "PLCC", "SOT-353", "SOT-363", "SC-70", "TO-220",
        "TO-92",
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
    name.contains("SOT-223").then_some(4)
}

/// The distance between pads that is part of the names of footprints in KiCad, such as
/// `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal`, and in EasyEDA, such as
/// `SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL`.
pub fn pitch_of(l: &Listed) -> Option<f64> {
    let number = |w: &str| {
        let w = w.strip_prefix('P')?;
        w.strip_suffix("mm").or(Some(w).filter(|w| w.contains('.')))?.parse::<f64>().ok()
    };
    l.footprint.split(['_', '-', ' ']).filter_map(number).find(|p| (0.2..60.0).contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_the_pitch() {
        let p = |footprint: &str| pitch_of(&Listed { footprint: footprint.into(), ..Default::default() });
        assert_eq!(p("R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"), Some(10.16));
        assert_eq!(p("SOIC-8_3.9x4.9mm_P1.27mm"), Some(1.27));
        assert_eq!(p("SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL"), Some(1.27));
        assert_eq!((p("DIP-8_W7.62mm"), p("PLCC-44"), p("Conn_P2")), (None, None, None));
    }

    #[test]
    fn names_promise_pads() {
        for (name, n) in [
            ("SOIC-8_3.9x4.9mm_P1.27mm", Some(8)),
            ("TSSOP-20_4.4x6.5mm_P0.65mm", Some(20)),
            ("HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm", Some(17)),
            ("QFN-20-1EP_4x4mm_P0.5mm", Some(21)),
            ("QFN-20_L4.0-W4.0-P0.50-BL-EP", Some(21)),
            ("SOL-28", Some(28)),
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
        let sure = |pads| Some(Promise { pads, sure: true });
        let likely = |pads| Some(Promise { pads, sure: false });
        assert_eq!(of("C3", "CP_Radial_D8.0mm_P3.80mm", None), likely(2));
        assert_eq!((of("Q3", "Odd", None), of("RV12", "Trimmer", None)), (likely(3), likely(3)));
        assert_eq!((of("D3", "SOT-23", None), of("H1", "HDR-TH_4P-P2.54-V-M", None)), (sure(3), likely(4)));
        assert_eq!((of("X1", "Crystal_HC18-U_Horizontal", None), of("R1", "", Some(8))), (likely(2), sure(8)));
        assert_eq!(of("J1", "USB_C_Receptacle", None), None);
    }
}
