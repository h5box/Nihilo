//! What a file name says about the layer in it.

use crate::inner::Inside;
use nihilo_ir::Face;

/// What a file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Copper(Face),
    /// Copper with a number; the first and the last are outside.
    Numbered(u32),
    Inner(Inside),
    Mask(Face),
    Paste(Face),
    Silk(Face),
    Outline,
    Drill,
    /// Drawings for people, glue, and other things that say nothing about nets.
    Other,
}

use Face::{Bottom, Top};

/// File extensions that mean a layer, of Protel and everybody who copied them, of
/// Eagle, OrCAD and Target.
const EXTENSIONS: &[(&str, Role)] = &[
    ("gtl", Role::Copper(Top)),
    ("gbl", Role::Copper(Bottom)),
    ("gts", Role::Mask(Top)),
    ("gbs", Role::Mask(Bottom)),
    ("gto", Role::Silk(Top)),
    ("gbo", Role::Silk(Bottom)),
    ("gtp", Role::Paste(Top)),
    ("gbp", Role::Paste(Bottom)),
    ("gko", Role::Outline),
    ("gm1", Role::Outline),
    ("gml", Role::Outline),
    ("gta", Role::Other),
    ("gba", Role::Other),
    ("gpt", Role::Other),
    ("gpb", Role::Other),
    ("gdl", Role::Other),
    ("gdd", Role::Other),
    ("gd1", Role::Other),
    ("gg1", Role::Other),
    ("apr", Role::Other),
    ("rep", Role::Other),
    ("cmp", Role::Copper(Top)),
    ("sol", Role::Copper(Bottom)),
    ("stc", Role::Mask(Top)),
    ("sts", Role::Mask(Bottom)),
    ("plc", Role::Silk(Top)),
    ("pls", Role::Silk(Bottom)),
    ("crc", Role::Paste(Top)),
    ("crs", Role::Paste(Bottom)),
    ("smt", Role::Mask(Top)),
    ("smb", Role::Mask(Bottom)),
    ("sst", Role::Silk(Top)),
    ("ssb", Role::Silk(Bottom)),
    ("spt", Role::Paste(Top)),
    ("spb", Role::Paste(Bottom)),
    ("asb", Role::Other),
    ("ast", Role::Other),
    ("fab", Role::Other),
    ("tl", Role::Copper(Top)),
    ("bl", Role::Copper(Bottom)),
    ("ts", Role::Mask(Top)),
    ("bs", Role::Mask(Bottom)),
    ("to", Role::Silk(Top)),
    ("bo", Role::Silk(Bottom)),
    ("tp", Role::Paste(Top)),
    ("bp", Role::Paste(Bottom)),
    ("ko", Role::Outline),
];

/// `name` without its directory; `common` is what all names of the set begin with,
/// which is the name of the board and says nothing.
pub fn role(name: &str, common: &str) -> Option<Role> {
    let own = name.strip_prefix(common).filter(|n| !n.is_empty()).unwrap_or(name);
    let extension = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    if let Some((_, role)) = EXTENSIONS.iter().find(|(e, _)| *e == extension) {
        return Some(*role);
    }
    let digits = extension.trim_start_matches("gp").trim_start_matches('g');
    if digits.len() < extension.len() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        return Some(Role::Inner(Inside { number: digits.parse().unwrap_or(0), plane: extension.starts_with("gp") }));
    }
    if extension.strip_prefix("gm").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) {
        return Some(Role::Other);
    }
    by_words(own)
}

fn by_words(name: &str) -> Option<Role> {
    let words = words(name);
    let compact: String = words.concat();
    let is = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let has = |list: &[&str]| list.iter().any(|w| compact.contains(w));
    let side = side(&words);
    if has(&["courtyard", "crtyd", "assembl", "assy", "drawing", "adhes", "glue", "comment", "drlmap", "drillmap", "document", "guide"])
        || is(&["fab", "eco", "margin", "user", "job", "map"])
    {
        return Some(Role::Other);
    }
    if has(&["outl", "profile", "edgecut", "contour", "dimension", "border", "boardshape", "keepout"]) || is(&["edge", "mill", "milling"]) {
        return Some(Role::Outline);
    }
    if has(&["drill", "holes"]) || is(&["drl", "pth", "npth", "nplt", "plt"]) {
        return Some(Role::Drill);
    }
    if has(&["paste", "cream", "stencil", "metalmask"]) || is(&["spc", "sps", "spt", "spb"]) {
        return side.map(Role::Paste);
    }
    if has(&["mask", "resist", "stop"]) || is(&["smc", "sms", "smt", "smb", "sm"]) {
        return side.map(Role::Mask);
    }
    if has(&["silk", "legend", "overlay", "symbol", "slk", "posi", "screen"]) || is(&["sst", "ssb"]) {
        return side.map(Role::Silk);
    }
    if has(&["inner", "midlayer", "internalplane"]) {
        let number = words.iter().rev().find_map(|w| w.parse().ok()).unwrap_or(0);
        return Some(Role::Inner(Inside { number, plane: compact.contains("internalplane") }));
    }
    // `L2`, `lyr3`, `Conductive-1`, `In1_Cu`, `group1`
    let number = words.windows(2).find_map(|w| {
        let number = w[1].parse().ok()?;
        ["l", "lyr", "layer", "conductive", "in", "cu", "copper", "signal", "etch", "group"]
            .contains(&w[0].as_str())
            .then_some((w[0].as_str(), number))
    });
    match (number, side) {
        (Some(("in", number)), _) => Some(Role::Inner(Inside { number, plane: false })),
        (_, Some(side)) if is(&["cu", "copper", "etch", "top", "bottom", "bot", "front", "back", "layer"]) || number.is_some() => {
            Some(Role::Copper(side))
        }
        (Some((_, n)), None) => Some(Role::Numbered(n)),
        _ => None,
    }
}

fn side(words: &[String]) -> Option<Face> {
    let of = |w: &String| match w.as_str() {
        "top" | "t" | "f" | "front" | "component" | "comp" | "primary" | "prm" | "prim" | "a" | "spc" | "smc" | "spt" | "smt" | "sst"
        | "tslk" => Some(Top),
        "bottom" | "bot" | "b" | "back" | "secondary" | "sec" | "sps" | "sms" | "spb" | "smb" | "ssb" | "bslk" => Some(Bottom),
        // `topmask`, `bottomsilk`, `frontmask`
        w if w.starts_with("top") || w.starts_with("front") => Some(Top),
        w if w.starts_with("bot") || w.starts_with("back") => Some(Bottom),
        _ => None,
    };
    words.iter().rev().find_map(of)
}

/// Whether the name of a drill file says that its holes are plated.
pub fn plated(name: &str, common: &str) -> Option<bool> {
    let own = name.strip_prefix(common).filter(|n| !n.is_empty()).unwrap_or(name);
    let compact: String = words(own).concat();
    if ["npth", "nonplated", "unplated", "notplated", "nplated", "nplt"].iter().any(|w| compact.contains(w)) {
        Some(false)
    } else if ["pth", "plated", "plt"].iter().any(|w| compact.contains(w)) {
        Some(true)
    } else {
        None
    }
}

/// Whether the name of a drill file says that its holes end inside of a board with so many layers.
pub fn ends_inside(name: &str, common: &str, layers: usize) -> bool {
    let own = name.strip_prefix(common).filter(|n| !n.is_empty()).unwrap_or(name);
    let words = words(own);
    if words.iter().any(|w| ["blind", "buried", "microvia"].contains(&w.as_str())) {
        return true;
    }
    let layer = |w: &[String]| ["l", "in", "inner", "layer", "lyr"].contains(&w[0].as_str()).then(|| w[1].parse::<usize>().ok())?;
    let named: Vec<usize> = words.windows(2).filter_map(layer).collect();
    !named.is_empty() && named != [1, layers]
}

/// Parts between signs, between a small and a capital letter, and between letters
/// and digits, all in small letters.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    let mut last = ' ';
    for c in name.chars() {
        let new = last.is_lowercase() && c.is_uppercase() || last.is_ascii_digit() != c.is_ascii_digit();
        if !c.is_alphanumeric() || new {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().expect("there is always one").extend(c.to_lowercase());
        }
        last = c;
    }
    out.retain(|w| !w.is_empty());
    out
}

/// What all names begin with, up to the last sign between words.
pub fn common_prefix<'a>(names: &[&'a str]) -> &'a str {
    let Some(first) = names.first().filter(|_| names.len() > 2) else { return "" };
    let same = |i: usize| names.iter().all(|n| n.as_bytes().get(i) == first.as_bytes().get(i));
    let length = (0..first.len()).take_while(|i| same(*i)).count();
    let word = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
    if first.is_char_boundary(length) && names.iter().all(|n| !word(n.as_bytes().get(length))) {
        return &first[..length];
    }
    let end = (0..=length).rev().find(|&i| i == 0 || first.is_char_boundary(i) && !first.as_bytes()[i - 1].is_ascii_alphanumeric());
    &first[..end.unwrap_or(0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_many_programs() {
        let inner = |number| Role::Inner(Inside { number, plane: false });
        let expected = [
            (
                Role::Copper(Top),
                "x-F_Cu.gbr F.Cu.gbr x.GTL copper_top.gbr copper_top_l1.gbr Top.pho TOP.art x.top.gbr l1_primary.art x.front.gbr Gerber_TopLayer.GTL EtchLayerTop.gdo x.cmp tl IRNAS1.2.Top mainboard_Top.gbr 80101_0125_F200_L01_Top.gdo",
            ),
            (
                Role::Copper(Bottom),
                "x-B_Cu.gbr B.Cu.gbr x.GBL copper_bottom.gbr Bottom.pho BOTTOM.art x.bottom.gbr l4_secondary.art x.back.gbr Gerber_BottomLayer.GBL EtchLayerBottom.gdo x.sol bl x.Bot 80101_0125_F200_L12_Bottom.gdo",
            ),
            (
                Role::Mask(Top),
                "x-F_Mask.gbr F.Mask.gbr x.GTS soldermask_top.gbr SMT.pho Solder_Mask_Top.art x.topmask.gbr x.frontmask.gbr mask_prm.art Gerber_TopSolderMaskLayer.GTS SoldermaskTop.gdo x.stc x.StopTop mainboard_TopMask.gbr Resist-A.fph MinnowMax_smc_GAF.art",
            ),
            (
                Role::Mask(Bottom),
                "x-B_Mask.gbr x.GBS soldermask_bottom.gbr SMB.pho Solder_Mask_Bottom.art mask_sec.art Gerber_BottomSolderMaskLayer.GBS SoldermaskBottom.gdo x.sts Resist-B.fph x.StopBot",
            ),
            (
                Role::Paste(Top),
                "x-F_Paste.gbr x.GTP solderpaste_top.gbr paste_prm.art Gerber_TopPasteMaskLayer.GTP SolderPasteTop.gdo x.crc MetalMask-A.fph x.PasteTop MinnowMax_spc.art",
            ),
            (Role::Paste(Bottom), "x-B_Paste.gbr x.GBP solderpaste_bottom.gbr paste_sec.art SolderPasteBottom.gdo MetalMask-B.fph"),
            (
                Role::Silk(Top),
                "x-F_Silkscreen.gbr x-F_SilkS.gbr F.SilkS.gbr x.GTO silkscreen_top.gbr SST.pho silk_screen_top.art x.topsilk.gbr silk_prm.art Gerber_TopSilkLayer.GTO Gerber_TopSilkscreenLayer.GTO x.plc Symbol-A.fph x.PosiTop SilkscreenTop.gdo",
            ),
            (
                Role::Silk(Bottom),
                "x-B_Silkscreen.gbr x-B_SilkS.gbr x.GBO silkscreen_bottom.gbr x.backsilk.gbr SSB.pho x.bottomsilk.gbr silk_sec.art x.pls Symbol-B.fph",
            ),
            (
                Role::Outline,
                "x-Edge_Cuts.gbr x-Edge.Cuts.gm1 x.GKO x.GM1 profile.gbr Gerber_BoardOutline.GKO Gerber_BoardOutlineLayer.GKO mainboard_BoardOutline.gbr x.outline.gbr BoardOutlline.gdo x.Outline dimension.gbr ko",
            ),
            (Role::Drill, "x-PTH-drl.gbr Drill.gbr drl.gbr ThruHolePlated-drill.gbr"),
            (inner(1), "x-In1_Cu.gbr In1.Cu.gbr x.G1 Gerber_InnerLayer1.G1 x_MidLayer1.gbr"),
            (inner(2), "copper_inner_l2.gbr In2.Cu.gbr"),
            (inner(12), "x.G12"),
            (Role::Inner(Inside { number: 2, plane: true }), "x.GP2 InternalPlane2.gbr"),
            (Role::Numbered(2), "Layer2.pho LAYER_2.art l2_gnd.art MinnowMax_lyr2.art Conductive-2.fph x.group2.gbr"),
            (
                Role::Other,
                "x-F_Courtyard.gbr x-F_Fab.gbr x-User_Drawings.gbr x-Margin.gbr x.GM13 x.GPT x.GD1 assy1.art fab1.art Assembly.art DrillDrawingThrough.gdo x.fab.gbr x-F_Adhesive.gta x-drl_map.gbr MinnowMax_fab.art",
            ),
        ];
        for (role, names) in expected {
            for name in names.split(' ') {
                assert_eq!(super::role(name, ""), Some(role), "{name}");
            }
        }
        for unknown in ["PWR.art", "GND2.art", "board.gbr", "abc.ger", "layers.gbr"] {
            assert_eq!(super::role(unknown, ""), None, "{unknown}");
        }
    }

    #[test]
    fn the_name_of_the_board_says_nothing() {
        let names = ["Top_Board-F_Cu.gbr", "Top_Board-B_Cu.gbr", "Top_Board-B_Mask.gbr"];
        let common = common_prefix(&names);
        assert_eq!(common, "Top_Board-");
        assert_eq!(names.map(|n| role(n, common)), [Some(Role::Copper(Top)), Some(Role::Copper(Bottom)), Some(Role::Mask(Bottom))]);
        assert_eq!(common_prefix(&["Top.pho", "Tool.pho", "To.pho"]), "");
        assert_eq!(common_prefix(&["a-b.gbr"]), "");
        assert_eq!(plated("depth-NPTH.drl", ""), Some(false));
        assert_eq!(plated("depth-PTH.drl", "depth-"), Some(true));
        assert_eq!(plated("x.unplated-drill.cnc", ""), Some(false));
        assert_eq!(plated("ThruHoleNonPlated.ncd", ""), Some(false));
        assert_eq!(plated("x.drl", ""), None);
        for name in ["x-L1-L2.drl", "x-front-in1.drl", "x_blind.txt", "x-L2-L3.drl"] {
            assert!(ends_inside(name, "", 4), "{name}");
        }
        for name in ["x-PTH.drl", "x-L1-L4.drl", "drill_1_16.xln", "x.drl"] {
            assert!(!ends_inside(name, "", 4), "{name}");
        }
    }
}
