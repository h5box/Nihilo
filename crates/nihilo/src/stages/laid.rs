//! Boards that are laid out once.

use super::Taken;
use super::judged::{another, drawn};
use crate::made_by::LAYOUT;
use nihilo_fab::{Heard, LayoutOptions, Shown};
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Project;

/// What a layout follows from: the device as [`nihilo_fab::reads`] shows it, which is all that the layout gets to see, and a name for it.
/// Of an enclosure that is where its walls are, and how much room the plungers over the buttons need: one that gets higher, rounder or
/// another colour keeps the board as long as they do. Where copper gets warm all of the case counts, for it keeps the heat inside.
fn of_the_board(design: &Design, shown: &Shown) -> (Design, String) {
    use nihilo_geom::plunger::Plunger;
    let (seen, warm) = nihilo_fab::reads(design, shown);
    let buttons = design.real_parts().flat_map(|(part, _)| design.body(part).openings.iter().map(move |o| (part, o)));
    let plungers = buttons.filter_map(|(part, o)| Plunger::of(design, part, o).map(|p| (part, p.room(), p.clear_below())));
    let walls = design.enclosure.as_ref().map(|e| (e.gap_mm, e.wall_mm, plungers.collect::<Vec<_>>()));
    let case = if warm { format!("{:?}", design.enclosure) } else { format!("{walls:?}") };
    let bare = Design { enclosure: None, ..seen.clone() };
    (seen, kept::name(&[&kept::device(&bare), &case]))
}

fn layout_name(device: &str, shown: &Shown, o: &LayoutOptions) -> String {
    kept::name(&[device, &format!("{o:?} {shown:?}")])
}

/// The layout of the device with room for what the runs have shown, unless it was made before.
pub fn laid_out(p: &Project, design: &Design, shown: &Shown, o: &LayoutOptions, taken: &Taken, w: &mut Watch) -> Result<Layout, Diags> {
    laid_out_early(p, design, shown, o, taken, w, &mut |_, _| ())
}

/// Somebody who looks at boards that are not the last ones, see [`nihilo_fab::Heard::Board`].
pub type Early<'a> = &'a mut dyn FnMut(&Layout, &mut Watch);

/// The same for somebody who wants to see the best board so far whenever there is a better one. Of a board that is known already
/// nobody sees any but the last.
pub fn laid_out_early(
    p: &Project,
    design: &Design,
    shown: &Shown,
    o: &LayoutOptions,
    taken: &Taken,
    w: &mut Watch,
    early: Early,
) -> Result<Layout, Diags> {
    let store = Kept::made_by(p.build_dir(), "layout", LAYOUT);
    let kept = laid(&store, design, shown, o, taken, w, early)?;
    let name = layout_name(&of_the_board(design, shown).1, shown, o);
    if !drawn(&name) {
        return Ok(kept);
    }
    let again = laid(&Kept::nowhere(), design, shown, o, &Taken::default(), w, &mut |_, _| ())?;
    if again == kept {
        return Ok(kept);
    }
    store.put(&name, &again);
    Err(another("the layout of the board", &name).into())
}

fn laid(
    store: &Kept,
    design: &Design,
    shown: &Shown,
    o: &LayoutOptions,
    taken: &Taken,
    w: &mut Watch,
    early: Early,
) -> Result<Layout, Diags> {
    let (seen, device) = of_the_board(design, shown);
    let name = layout_name(&device, shown, o);
    if let Some(l) = store.get(&name) {
        taken.add("boards laid out", (1, 1));
        return Ok(l);
    }
    // More vias come last as well.
    if let Some(bare) = nihilo_fab::unpierced(design) {
        let l = nihilo_fab::pierced(&seen, shown, laid(store, &bare, shown, o, taken, w, early)?);
        store.put(&name, &l);
        return Ok(l);
    }
    // Words come last: whoever moves one keeps the board. Only where one finds no room is the board laid out around them. What
    // comes out depends on the source alone, and not on what was laid out before.
    let bare = nihilo_fab::unlettered(design);
    // A complete board without its words is a better sight than the first tries around them.
    let anew = bare.is_some();
    if let Some(bare) = bare {
        let l = laid(store, &bare, shown, o, taken, w, early)?;
        if let Some(l) = nihilo_fab::lettered(&seen, l) {
            store.put(&name, &l);
            return Ok(l);
        }
        w.say("not every `text` of the source finds room on this board: it is laid out anew, around them");
    } else {
        taken.add("boards laid out", (0, 1));
    }
    // What comes out never depends on the last board. It only says why there is another one.
    let last = kept::name(&["last", &device, &format!("{o:?}")]);
    if let Some(changed) = store.get(&last).and_then(|before| other_currents(design, &before, shown)) {
        w.say(format!("the scenarios show other currents than for the last board, so it is laid out anew: {changed}"));
    }
    w.say("placing and routing the board");
    // Why a board cannot be made is told with the places in the source and the names of the parts, which the layout did not get to see.
    let mut hear = |heard: Heard| match heard {
        Heard::Word(what) => w.say(what),
        Heard::Board(l) if !anew => early(l, w),
        Heard::Board(_) => (),
    };
    let l = nihilo_fab::layout_heard(&seen, shown, o, &mut hear)
        .or_else(|_| nihilo_fab::layout_for(design, shown, o, &mut |what| w.say(what)))?;
    store.put(&name, &l);
    store.put(&last, shown);
    Ok(l)
}

/// Whether the board has been laid out already, and [`laid_out`] will take no time.
pub fn laid_before(p: &Project, design: &Design, shown: &Shown, o: &LayoutOptions) -> bool {
    Kept::made_by(p.build_dir(), "layout", LAYOUT).get::<Layout>(&layout_name(&of_the_board(design, shown).1, shown, o)).is_some()
}

/// `HEAVY 4.2 A instead of 3.2 A`: what one board has to carry and the other had not, the largest first.
fn other_currents(d: &Design, before: &Shown, now: &Shown) -> Option<String> {
    let of = |all: &[(NetId, f64)], net: NetId| all.iter().find(|x| x.0 == net).map(|x| x.1);
    let amps_told = |v: Option<f64>| v.map_or("no more than any track carries".into(), |v| format_si(v, Unit::Ampere));
    let volts_told = |v: Option<f64>| v.map_or("no high voltage".into(), |v| format_si(v, Unit::Volt));
    let mut out: Vec<(f64, String)> = Vec::new();
    for (net, n) in d.nets.iter().enumerate() {
        let amps = (of(&before.nets, net), of(&now.nets, net));
        if amps.0 != amps.1 {
            let text = format!("{} {} instead of {}", n.name, amps_told(amps.1), amps_told(amps.0));
            out.push((amps.0.unwrap_or(0.0).max(amps.1.unwrap_or(0.0)), text));
        }
        let volts = (of(&before.volts, net), of(&now.volts, net));
        if volts.0 != volts.1 {
            out.push((0.0, format!("{} {} instead of {}", n.name, volts_told(volts.1), volts_told(volts.0))));
        }
    }
    if out.is_empty() && before.most != now.most {
        out.push((0.0, "the parts of a net share its current in another way".into()));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    const TOLD: usize = 4;
    let more = out.len().saturating_sub(TOLD);
    let mut text = out.into_iter().take(TOLD).map(|x| x.1).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text += &format!(" and {more} more");
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A case that changes nothing for the board keeps it. Whoever is told all of the case comes to the same board, so nothing was left
    /// out that decides about it.
    #[test]
    fn a_higher_case_keeps_the_board() {
        const CASE: &str = "enclosure { wall 2mm; gap 0.4mm; below 3mm; above 0.8mm; corner 3mm; material \"PETG\" }";
        let of = |button: bool, case: &str| {
            let on = if button { "sw: Button" } else { "r2: Res(1k)" };
            let text = format!(
                "use passive\nuse switch/ts1187a\ndevice X {{\n net VCC 5V\n net GND ground\n \
                 VCC -- r: Res(1k) -- {on} -- GND\n VCC -- c: Cap(22uF) -- GND\n board {{ size 24mm x 20mm; layers 2 }}\n {case}\n}}\n"
            );
            let mut project = Project::detached();
            project.overlay.insert("hw/main.nhl".into(), text);
            let c = nihilo_lang::compile(&project);
            c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
        };
        let laid = |d: &Design| {
            let l = nihilo_fab::layout_for(d, &Shown::default(), &LayoutOptions::default(), &mut |_| ());
            l.unwrap_or_else(|e| panic!("{e:?}"))
        };
        for button in [false, true] {
            let (first, before) = (of(button, CASE), of_the_board(&of(button, CASE), &Shown::default()).1);
            let board = laid(&first);
            let keeps = [("above 0.8mm", "above 8mm"), ("below 3mm", "below 4mm"), ("corner 3mm", "corner 1mm"), ("PETG", "ASA")];
            for (from, to) in keeps {
                let other = of(button, &CASE.replace(from, to));
                assert!(other != first, "{to}");
                // Under a higher lid the button gets a plunger, and that needs room.
                let same = !button || !to.starts_with("above");
                assert_eq!(of_the_board(&other, &Shown::default()).1 == before, same, "{to}");
                assert_eq!(laid(&other) == board, same, "{to}");
            }
            for (from, to) in [("wall 2mm", "wall 3mm"), ("gap 0.4mm", "gap 1mm"), (CASE, "")] {
                assert_ne!(of_the_board(&of(button, &CASE.replace(from, to)), &Shown::default()).1, before, "{to}");
            }
        }
    }

    /// What the source says besides, in a device with a strong current or without one.
    fn told(amps: &str, value: &str, more: &str, case: &str) -> Design {
        let text = format!(
            "use passive\ndevice X {{\n net VCC 5V {amps}\n net GND ground\n VCC -- r: Res({value}) -- GND\n VCC -- c: Cap(22uF) -- GND\n \
             board {{ size 24mm x 20mm; layers 2 }}\n {more}\n {case}\n}}\n"
        );
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), text);
        let c = nihilo_lang::compile(&project);
        c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
    }

    /// Copper with a strong current is as warm as its room makes it, and the case keeps the heat inside. A board without one does not ask.
    #[test]
    fn a_warmer_room_lays_out_anew_where_copper_gets_warm() {
        let name = |d: &Design| of_the_board(d, &Shown::default()).1;
        for (amps, other) in [("amps 3A", true), ("", false)] {
            let of = |room: &str, above: &str| name(&told(amps, "1k", room, &format!("enclosure {{ wall 2mm; above {above} }}")));
            let before = of("limits { ambient 0C..25C }", "1mm");
            assert_eq!(of("limits { ambient 0C..40C }", "1mm") != before, other, "{amps}: the room");
            assert_eq!(of("limits { ambient 0C..25C }", "9mm") != before, other, "{amps}: the case");
        }
    }

    /// Whatever the layout does not read keeps the board, and what it reads does not.
    #[test]
    fn another_value_keeps_the_board() {
        let name = |d: &Design| of_the_board(d, &Shown::default()).1;
        for amps in ["amps 3A", ""] {
            let first = told(amps, "1k", "", "");
            let before = name(&first);
            assert_eq!(name(&told(amps, "2.2k", "", "")), before, "another resistor in the same case");
            let with = |change: &dyn Fn(&mut Design)| {
                let mut d = first.clone();
                change(&mut d);
                name(&d)
            };
            assert_eq!(with(&|d| d.parts[0].source.price_usd = vec![(1, 7.0)]), before, "a price");
            assert_eq!(with(&|d| d.says.push("Mind the gap.".into())), before, "a sentence");
            assert_eq!(with(&|d| d.defs[0].assumes.push("nothing".into())), before, "what a model leaves out");
            assert_ne!(with(&|d| d.parts[0].source.by_hand = true), before, "a part whose name has to be printed");
            let shunt = |d: &mut Design| {
                let resistor = d.parts.iter_mut().flat_map(|p| &mut p.elements).find(|e| e.kind == ElementKind::Resistor).unwrap();
                resistor.params.insert("ohms".into(), 0.01);
            };
            assert_ne!(with(&shunt), before, "a shunt");
            assert_ne!(with(&|d| d.board.width_mm += 1.0), before, "the board");
        }
    }
}
