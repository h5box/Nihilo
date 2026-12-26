//! Whether the magnet on a shaft gives the chip below it the field it needs.

use crate::facts::Facts;
use nihilo_ir::*;

/// Up to where a hint looks for a gap that does, mm, and how fine.
const FARTHEST_MM: f64 = 50.0;
const STEP_MM: f64 = 0.1;

pub fn check(f: &Facts, out: &mut Diags) {
    let d = f.d;
    for (id, _) in d.real_parts() {
        let felt = d.def(id).needs.iter().find_map(|n| if let Need::Magnet(felt) = n { Some(*felt) } else { None });
        let Some(felt) = felt else { continue };
        let asked = format!("{} to {} mT", felt.field.min, felt.field.max);
        let mut magnets = d.board.shaft_magnets.iter().filter(|m| m.over == id).peekable();
        if magnets.peek().is_none() {
            let text = format!("`{}` needs a magnet above it that gives {asked}, and nobody says which", d.parts[id].path);
            let help = "write for example `magnet 6mm x 2.5mm N35 over PART gap 0.5mm..2mm` in `board`, `outside` behind it if the case lies \
                        between: its field is computed then, and it stands in the list of what to buy";
            out.push(f.about(Diag::note("C076", text).help(help), id));
        }
        for m in magnets {
            let away = m.away_mm(d);
            let fields = m.fields(&felt, away, d.limits.ambient_c);
            // A digit less than the field of a real magnet is known by.
            let tenth = |v: f64| (v * 10.0).round() / 10.0;
            if tenth(fields.min) >= felt.field.min && tenth(fields.max) <= felt.field.max {
                continue;
            }
            let (low, high) = (tenth(fields.min), tenth(fields.max));
            let text = format!(
                "the magnet over `{}` lies {} to {} mm above it and gives {low} to {high} mT where the chip feels it, which needs {asked}",
                d.parts[id].path,
                tenth(away.min),
                tenth(away.max)
            );
            out.push(f.about(Diag::warning("C076", text).help(help(m, &felt, away, d)), id));
        }
    }
}

/// The gaps with which this magnet would do, or that none does.
fn help(m: &ShaftMagnet, felt: &Felt, away: Range, d: &Design) -> String {
    let holds = |k: &usize| {
        let at = *k as f64 * STEP_MM;
        let fields = m.fields(felt, Range::new(at, at), d.limits.ambient_c);
        fields.min >= felt.field.min && fields.max <= felt.field.max
    };
    let good: Vec<usize> = (0..=(FARTHEST_MM / STEP_MM) as usize).filter(holds).collect();
    let case = away.min - m.gap_mm.min;
    match (good.first(), good.last()) {
        (Some(a), Some(b)) if *b as f64 * STEP_MM >= case => {
            let shown = |mm: f64| format!("{:.1}", mm.max(0.0));
            let (from, to) = (*a as f64 * STEP_MM - case, *b as f64 * STEP_MM - case);
            format!(
                "this magnet does with `gap {}mm..{}mm`; a wider or thicker one, or a better grade, does from farther away",
                shown(from),
                shown(to)
            )
        }
        (Some(_), Some(b)) => format!(
            "this magnet does only up to {:.1} mm above the chip, and the case takes {case:.1} mm: a wider and thicker one, a lower lid, or the \
             chip on the side of the board that is nearer to it",
            *b as f64 * STEP_MM
        ),
        _ => "this magnet does at no distance: another size, or another grade".into(),
    }
}
