//! What the current, the voltage and the impedance of a net ask of its copper.

use crate::impedance::Section;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BoardSpec, Copper, Design, NetClass, NetId, NetPair, Pad, PartId};
use std::sync::{Mutex, PoisonError};

/// Kelvin by which a track may get warmer than the board around it.
pub const WARMER_K: f64 = 10.0;
/// From this on the voltage between two nets asks for more than any factory does.
pub const HIGH_VOLTS: f64 = 30.0;

/// Up to so far from its own pad a track that leaves a pin may be closer to the pins beside it than
/// their volts ask for: as close as `clearance` allows, for the maker put the pins no farther apart.
pub const PIN_RELIEF_MM: f64 = 0.25;

/// Width at which a track gets [`WARMER_K`] warmer than the board, by IPC-2221: amperes
/// = k x kelvin^0.44 x (square mils)^0.725, with half the k for a track inside.
pub fn width_for_mm(board: &BoardSpec, layer: Copper, amps: f64) -> f64 {
    let k = if board.face(layer).is_some() { 0.048 } else { 0.024 };
    let square_mils = (amps / (k * WARMER_K.powf_(0.44))).powf_(1.0 / 0.725);
    square_mils * 0.0254 * 0.0254 / (board.copper_um_of(layer) * 1e-3)
}

/// Amperes that one via carries: Texas Instruments, SLVA959B, by the width of its hole.
pub fn via_amps(drill_mm: f64) -> f64 {
    /// Mils and amperes.
    const TABLE: [(f64, f64); 4] = [(8.0, 0.55), (10.0, 0.81), (12.0, 0.84), (16.0, 1.1)];
    let mils = drill_mm / 0.0254;
    // 0.3 mm is sold as 12 mil. Below the table by the area of its thinnest barrel.
    let known = TABLE.iter().rev().find(|(m, _)| *m <= mils + 0.2);
    known.map_or(TABLE[0].1 * mils / TABLE[0].0, |(_, amps)| *amps)
}

/// Vias that a net needs wherever all of its current changes the layer.
pub fn vias_for(board: &BoardSpec, amps: f64) -> usize {
    (amps / via_amps(board.rules.via_drill_mm)).ceil() as usize
}

/// Whether the pads of a net are joined solidly with its areas even where a hole goes through
/// them. Spokes as wide as a supply track make soldering easy; there may be room for a single
/// one, and all of the current goes through it.
pub fn is_solid(board: &BoardSpec, class: &NetClass) -> bool {
    let r = &board.rules;
    let spoke = r.power_track_mm.max(r.track_mm);
    class.amps.is_some_and(|amps| width_for_mm(board, Copper::TOP, amps) > spoke)
}

/// Whether a net carries more than a track for signals does. It is laid like a supply then, whether
/// anybody knows its voltage or not.
pub fn is_heavy(board: &BoardSpec, class: &NetClass) -> bool {
    class.amps.is_some_and(|amps| width_for_mm(board, Copper::TOP, amps) > board.rules.track_mm)
}

/// Whether narrow holes may go through a pad, though solder runs into them: one that leads heat
/// away, or the tab of a part through which much flows. Beside the tab there is seldom room for
/// as many vias as the current needs (TI, SLVA959B, puts them below the transistors as well).
/// Where the solder of such a pad is divided into windows, each of them is a part of it.
pub fn takes_vias(d: &Design, part: PartId, pad: &Pad) -> bool {
    let (fp, net) = (d.footprint(part), d.pad_net(part, pad));
    let much = net.is_some_and(|n| is_solid(&d.board, &d.nets[n].class));
    let holds = |whole: &Pad| {
        let within = |at: f64, half: f64, middle: f64, most: f64| (at - middle).abs() + half <= most + 1e-6;
        whole.num == pad.num && within(pad.x, pad.w / 2.0, whole.x, whole.w / 2.0) && within(pad.y, pad.h / 2.0, whole.y, whole.h / 2.0)
    };
    fp.pads.iter().any(|whole| holds(whole) && (fp.is_thermal(whole) || much && fp.is_tab(whole)))
}

/// The most volts that can stand between two nets: one may be off while the other is at
/// its highest. A signal of which the source says nothing counts as ground.
pub fn volts_between(d: &Design, a: NetId, b: NetId) -> f64 {
    let [a, b] = [a, b].map(|n| d.nets[n].reaches_volts().unwrap_or(0.0));
    if a * b < 0.0 { (a - b).abs() } else { a.abs().max(b.abs()) }
}

/// Where two pieces of copper face each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Between {
    /// Inside the board.
    Inside,
    /// Outside, at least one of them under the solder mask.
    Covered,
    /// Outside, both of them pads.
    Bare,
}

/// Millimetres that so many volts need between two nets, nothing up to [`HIGH_VOLTS`],
/// where the factory's own limit is wider. By table 6-1 of IPC-2221 as pcb-toolkit has
/// it, <https://docs.rs/crate/pcb-toolkit/latest/source/src/spacing.rs>: its rows B1, B4 and
/// B2, the last two wider than in other copies of the table. Bare copper never gets less than
/// covered copper, which that table has the other way round from 100 V to 150 V.
pub fn spacing_mm(volts: f64, at: Between) -> f64 {
    const UP_TO: [f64; 7] = [HIGH_VOLTS, 50.0, 100.0, 150.0, 170.0, 300.0, 500.0];
    let (row, slope) = match at {
        Between::Inside => ([0.0, 0.1, 0.1, 0.2, 0.2, 0.2, 0.25], 0.0025),
        Between::Covered => ([0.0, 0.3, 0.3, 0.8, 0.8, 0.8, 1.6], 0.00305),
        Between::Bare => ([0.0, 0.64, 0.64, 0.8, 1.25, 1.25, 2.5], 0.005),
    };
    match UP_TO.iter().position(|v| volts <= *v) {
        Some(i) => row[i],
        None => row[6] + (volts - 500.0) * slope,
    }
}

/// How the two tracks of a pair are laid in one layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairForm {
    pub width_mm: f64,
    pub gap_mm: f64,
    /// What comes out. Other than asked for if no width within reach gives it.
    pub ohms: f64,
}

/// Solder mask over a pair. The permittivity is that of the factory's list; its 0.015 mm on copper and 0.030 mm
/// beside it lie on both sides of the one thickness that the section has.
const MASK_MM: f64 = 0.02;
const MASK_ER: f64 = 3.8;
/// Wider tracks do not reach the pads of any plug or chip.
const WIDEST_PAIR_MM: f64 = 1.0;

/// The cross section of a pair in this layer, with an unbroken plane on the next layer, or
/// inside on both next ones, and ground beside it.
pub fn pair_section(board: &BoardSpec, layer: Copper, width: f64, gap: f64) -> Section {
    let sheets = board.dielectrics();
    let above = layer.index().checked_sub(1).map(|i| sheets[i]);
    let below = sheets.get(layer.index()).copied();
    let thick = board.copper_um_of(layer) * 1e-3;
    let (near, far) = match (above, below) {
        (Some(a), Some(b)) if a.mm < b.mm => (a, Some(b)),
        (a, Some(b)) => (b, a),
        (a, None) => (a.expect("a board has two layers at least"), None),
    };
    Section {
        width,
        gap,
        thick,
        height: near.mm,
        er: near.er,
        beside: Some(board.rules.clearance_mm),
        mask: far.is_none().then_some((MASK_MM, MASK_ER)),
        lid: far.map(|d| (thick + d.mm, d.er)),
    }
}

/// Width and gap that give a pair its impedance in a layer, see [`pair_section`]. As close
/// as the rules allow; if even the thinnest track is too wide for that, the two move apart.
pub fn pair_form(board: &BoardSpec, layer: Copper, ohms: f64) -> PairForm {
    /// What was found before, by the section with the least sizes and the ohms asked for,
    /// on which alone it depends: every attempt at a layout and every check asks again, and
    /// a dozen fields take most of a second.
    static KNOWN: Mutex<Vec<(Section, f64, PairForm)>> = Mutex::new(Vec::new());
    let asked = pair_section(board, layer, board.rules.track_mm, board.rules.clearance_mm);
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let before = known().iter().find(|(s, o, _)| *s == asked && *o == ohms).map(|(.., f)| *f);
    before.unwrap_or_else(|| {
        let form = find_form(board, layer, ohms);
        known().push((asked, ohms, form));
        form
    })
}

fn find_form(board: &BoardSpec, layer: Copper, ohms: f64) -> PairForm {
    let r = &board.rules;
    let made = |width: f64, gap: f64| {
        let s = pair_section(board, layer, width, gap);
        PairForm { width_mm: width, gap_mm: gap, ohms: s.differential_ohms() }
    };
    // Hundredths of a millimetre: finer than any factory etches.
    let steps = |mm: f64| (mm * 100.0 - 1e-6).ceil() as u32;
    let (thin, close) = (steps(r.track_mm), steps(r.clearance_mm));
    let mm = |steps: u32| f64::from(steps) / 100.0;
    let nearest = |a: PairForm, b: PairForm| if (a.ohms - ohms).abs() <= (b.ohms - ohms).abs() { a } else { b };
    // Of two sizes between which it lies, halves the way until they are neighbours.
    let between = |mut low: u32, mut high: u32, form: &dyn Fn(u32) -> PairForm, rises: bool| {
        while high - low > 1 {
            let middle = (low + high) / 2;
            if (form(middle).ohms > ohms) == rises { high = middle } else { low = middle }
        }
        nearest(form(low), form(high))
    };
    if made(mm(thin), mm(close)).ohms >= ohms {
        let widest = steps(WIDEST_PAIR_MM).max(thin + 1);
        between(thin, widest, &|w| made(mm(w), mm(close)), false)
    } else {
        between(close, 10 * close, &|g| made(mm(thin), mm(g)), true)
    }
}

/// The pair a net belongs to.
pub fn pair_of(d: &Design, net: NetId) -> Option<&NetPair> {
    d.pairs.iter().find(|p| p.nets.contains(&net))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::DesignRules;

    /// The chart of IPC-2221 for 10 K: 1 A needs 0.30 mm of 35 um copper outside and 0.78 mm
    /// inside, as the calculators on the web say, <https://www.4pcb.com/trace-width-calculator.html>.
    #[test]
    fn widths_of_the_chart() {
        let board = BoardSpec { layers: 4, ..BoardSpec::default() };
        assert!((width_for_mm(&board, Copper(0), 1.0) - 0.300).abs() < 0.003);
        // They count with 35 um inside as well.
        let inside = width_for_mm(&board, Copper(1), 1.0) * board.copper_um_of(Copper(1)) / 35.0;
        assert!((inside - 0.781).abs() < 0.005, "{inside}");
    }

    /// A spoke of 0.4 mm carries 1.23 A.
    #[test]
    fn solid_where_a_spoke_is_too_narrow() {
        let class = |amps| NetClass { amps, ..NetClass::default() };
        let board = BoardSpec { rules: DesignRules { power_track_mm: 0.4, ..DesignRules::default() }, ..BoardSpec::default() };
        assert_eq!([None, Some(1.2), Some(1.3)].map(|amps| is_solid(&board, &class(amps))), [false, false, true]);
    }

    #[test]
    fn vias_of_the_table() {
        for (mils, amps) in [(8.0, 0.55), (10.0, 0.81), (12.0, 0.84), (14.0, 0.84), (16.0, 1.1), (40.0, 1.1), (4.0, 0.275)] {
            assert_eq!(via_amps(mils * 0.0254), amps, "{mils}");
        }
        assert_eq!(vias_for(&BoardSpec::default(), 10.0), 12);
    }

    /// Nothing asks for less when the voltage rises, nor for more where it is covered.
    #[test]
    fn spacing_only_grows() {
        let mut last = [0.0; 3];
        for volts in (0..700).map(f64::from) {
            let now = [Between::Inside, Between::Covered, Between::Bare].map(|at| spacing_mm(volts, at));
            assert!(now.iter().zip(&last).all(|(n, l)| n >= l), "{volts}");
            assert!(now[0] <= now[1] && now[1] <= now[2], "{volts}");
            last = now;
        }
        assert_eq!([30.0, 48.0, 100.0].map(|v| spacing_mm(v, Between::Covered)), [0.0, 0.3, 0.3]);
    }

    #[test]
    fn pairs_get_their_impedance() {
        let two = BoardSpec::default();
        let four = BoardSpec { layers: 4, ..two.clone() };
        let mut thin = BoardSpec { stackup: Some("JLC04161H-1080".into()), ..four.clone() };
        // So close to ground a track as wide as usual has too few ohms at any distance.
        let least = pair_form(&thin, Copper::TOP, 90.0);
        assert!(least.width_mm == thin.rules.track_mm && least.ohms < 80.0, "{least:?}");
        (thin.rules.track_mm, thin.rules.clearance_mm) = (0.1, 0.1);
        for (board, ohms) in [(&two, 90.0), (&four, 90.0), (&four, 100.0), (&four, 120.0), (&thin, 90.0), (&thin, 100.0)] {
            let f = pair_form(board, Copper::TOP, ohms);
            assert!((f.ohms / ohms - 1.0).abs() < 0.04, "{f:?} for {ohms}");
            assert!(f.width_mm >= board.rules.track_mm && f.gap_mm >= board.rules.clearance_mm, "{f:?}");
        }
    }
}
