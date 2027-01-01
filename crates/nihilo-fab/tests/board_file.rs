//! A finished board stays what it is, whatever the program would lay out today, as long as it fits the device.

use nihilo_fab::{Board, Fit, LayoutOptions, Shown, board_text, drc, layout};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::sync::OnceLock;

const SOURCE: &str = "use passive\nuse switch/ts1187a\ndevice X {\n net VCC 5V\n net GND ground\n net LIT\n net IDLE\n \
    VCC -- r: Res(1k) -- LIT -- sw: Button -- GND\n VCC -- c: Cap(22uF) -- GND\n VCC -- r2: Res(10k) -- IDLE -- c2: Cap(100nF) -- GND\n \
    board { size 30mm x 24mm; layers 2; text \"ONE\" near r }\n}\n";

fn of(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

fn changed(edits: &[(&str, &str)]) -> Design {
    of(&edits.iter().fold(SOURCE.to_string(), |text, (from, to)| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    }))
}

/// A board of the device that no placer would come to by itself: another seed.
fn board() -> &'static (Layout, String) {
    static MADE: OnceLock<(Layout, String)> = OnceLock::new();
    MADE.get_or_init(|| {
        let d = of(SOURCE);
        let l = layout(&d, &LayoutOptions { seed: 5, effort: 1 }).unwrap();
        assert!(!drc(&d, &l).has_errors() && !l.pours.is_empty() && !l.texts.is_empty(), "{:#?}", drc(&d, &l).0);
        let text = board_text(&d, &Shown::default(), &l).unwrap();
        (l, text)
    })
}

fn fits(d: &Design) -> Fit {
    Board::read(&board().1).unwrap().fits(d, &Shown::default())
}

/// Where the parts stand, by name.
fn stands(d: &Design, l: &Layout) -> Vec<(String, Placement)> {
    let mut all: Vec<_> = l.placements.iter().map(|p| (d.parts[p.part].path.clone(), Placement { part: 0, ..*p })).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn why(d: &Design) -> String {
    match fits(d) {
        Fit::Not(why) => why,
        Fit::Same(_) => panic!("it is the same"),
        Fit::Good(_) => panic!("it is good"),
    }
}

fn good(d: &Design) -> Layout {
    match fits(d) {
        Fit::Good(l) => l,
        Fit::Same(_) => panic!("it is the same"),
        Fit::Not(why) => panic!("{why}"),
    }
}

#[test]
fn it_comes_back_to_the_last_digit() {
    let Fit::Same(l) = fits(&of(SOURCE)) else { panic!("nothing has changed") };
    assert_eq!(l, board().0);
    assert_eq!(board_text(&of(SOURCE), &Shown::default(), &l).unwrap(), board().1);
}

/// What is no matter of the board, and where the lines of the source stand.
#[test]
fn another_value_is_the_same_board() {
    for edits in [[("1k", "1.5k")], [(" net VCC", "\n\n net VCC")]] {
        assert!(matches!(fits(&changed(&edits)), Fit::Same(_)), "{edits:?}");
    }
}

#[test]
fn what_still_fits_stays_where_it_is() {
    let old = of(SOURCE);
    // The order of the parts in the source is no matter either.
    let first = changed(&[("\n net VCC 5V", "\n net GND ground\n net VCC 5V"), ("5V\n net GND ground", "5V")]);
    let all = [("another order", first), ("larger", changed(&[("30mm x 24mm", "31mm x 25mm")])), ("renamed", changed(&[("LIT", "GLOW")]))];
    for (what, d) in all {
        let (Fit::Same(l) | Fit::Good(l)) = fits(&d) else { panic!("{what}: {}", why(&d)) };
        assert_eq!(stands(&d, &l), stands(&old, &board().0), "{what}");
        assert_eq!(l.tracks.len(), board().0.tracks.len(), "{what}");
        assert!(!drc(&d, &l).has_errors(), "{what}");
    }
    // Who goes takes the net along that nobody else has, and leaves the others alone.
    let less = changed(&[(" VCC -- r2: Res(10k) -- IDLE -- c2: Cap(100nF) -- GND\n", ""), (" net IDLE\n", "")]);
    let l = good(&less);
    let before: Vec<_> = stands(&old, &board().0).into_iter().filter(|(name, _)| name != "r2" && name != "c2").collect();
    assert_eq!(stands(&less, &l), before);
    assert!(!drc(&less, &l).has_errors());
}

#[test]
fn another_text_moves_no_part() {
    let d = changed(&[("\"ONE\"", "\"TWO\"")]);
    let l = good(&d);
    assert_eq!(stands(&d, &l), stands(&of(SOURCE), &board().0));
    assert!(l.texts.iter().any(|t| t.text == "TWO") && l.texts.iter().all(|t| t.text != "ONE"));
    assert_eq!(l.tracks, board().0.tracks);
}

#[test]
fn what_does_not_fit_is_named() {
    let more = changed(&[("layers 2", "layers 2; place r at 5mm 5mm rot 0deg")]);
    assert!(why(&more).contains("r "), "{}", why(&more));
    let part = changed(&[("VCC -- c: Cap(22uF) -- GND", "VCC -- c: Cap(22uF) -- GND\n VCC -- c9: Cap(1uF) -- GND")]);
    assert_eq!(why(&part), "c9 has no place on it");
    // Another net for a pin: its copper leads to the wrong place.
    assert!(!why(&changed(&[("LIT -- sw", "IDLE -- sw")])).is_empty());
    assert!(!why(&changed(&[("30mm x 24mm", "12mm x 11mm")])).is_empty());
}

/// More current than the board was made for is asked of the rules, and they may be content with what there is.
#[test]
fn what_scenarios_show_is_asked_again() {
    let plug = "part Plug { class other\nbrief \"Plug\"\npin 1 A passive\npin 2 B passive\nfootprint \"Plug\" {\n\
                pad 1 tht circle 4mm x 4mm at 0mm 0mm drill 2mm\npad 2 tht circle 4mm x 4mm at 6mm 0mm drill 2mm\n}\n\
                body 12mm x 6mm x 5mm leads 3mm color \"#202020\" }\n";
    let d = of(&format!(
        "{plug}device Passes {{\nnet GND ground\nnet HEAVY\na: Plug\nb: Plug\na.A -- HEAVY\na.B -- GND\nb.A -- HEAVY\nb.B -- GND\n\
         board {{ size 50mm x 20mm; layers 2; place a at 8mm 10mm rot 0deg; place b at 36mm 10mm rot 0deg }}\n}}"
    ));
    let heavy = d.net_by_name("HEAVY").unwrap();
    let shown = |amps: f64| Shown { nets: vec![(heavy, amps)], ..Shown::default() };
    let l = layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap();
    let kept = Board::read(&board_text(&d, &shown(0.5), &l).unwrap()).unwrap();
    assert!(matches!(kept.fits(&d, &shown(0.4)), Fit::Same(_)), "less");
    assert!(matches!(kept.fits(&d, &shown(0.6)), Fit::Good(_)), "a little more");
    let Fit::Not(why) = kept.fits(&d, &shown(25.0)) else { panic!("25 A through a usual track") };
    assert!(why.contains("now that HEAVY carries more"), "{why}");
}

#[test]
fn a_damaged_file_is_told_and_nobody_panics() {
    let text = &board().1;
    let wrong = |text: String| Board::read(&text).unwrap_err();
    assert!(wrong(text.replace("format = 1", "format = 2")).contains("format 2"));
    wrong(format!("<<<<<<< HEAD\n{text}"));
    wrong(text.replace("\"top ", "\"tap "));
    wrong(text.replace("outer ", "outer 1;2 "));
    wrong(text.replace("outer ", "outer 9223372036854775807,1 1,1 "));
    wrong(text.replacen("area top", "outer", 1));
    let placed = text.lines().find(|l| l.starts_with("\"r\" = ")).unwrap();
    wrong(text.replace(placed, "\"r\" = \"top NaN 1 0 0\""));
    for cut in (0..text.len()).step_by(997).filter(|i| text.is_char_boundary(*i)) {
        let _ = Board::read(&text[..cut]);
    }
}

/// A board that is not whole is none to be kept.
#[test]
fn a_missing_connection_is_not_kept() {
    let (l, d) = (&board().0, of(SOURCE));
    let hole = Unrouted { net: d.ground, from: (1.0, 1.0), to: (2.0, 2.0), obstacle: None };
    assert!(board_text(&d, &Shown::default(), &Layout { unrouted: vec![hole], ..l.clone() }).is_none());
}
