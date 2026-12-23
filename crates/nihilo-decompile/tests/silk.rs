//! Letters of another program: designators that KiCad draws in its own font are read
//! right or not at all.

mod common;

use common::layout::Dice;
use common::scratch;
use nihilo_decompile::gerber;
use nihilo_decompile::silk::{designator, read};
use nihilo_ir::Layer;
use std::fmt::Write;
use std::process::Command;

struct Printed {
    text: String,
    at: (f64, f64),
    rot: f64,
    layer: Layer,
}

/// Designators of all kinds and other texts, at many angles and sizes.
fn texts(count: usize) -> Vec<Printed> {
    let mut dice = Dice::new(7);
    let kinds = ["R", "C", "U", "D", "Q", "J", "L", "SW", "TP", "BZ", "LED", "X", "Y", "F", "K", "S", "T", "IC", "CN"];
    let words = ["REV 1.2", "GND", "+3V3", "SDA", "RESET", "Out 5V", "TX RX", "BOOT0", "Made 2023", "I2C"];
    let one = |i: usize| {
        let text = if i % 5 == 4 {
            words[dice.roll(words.len())].to_string()
        } else {
            format!("{}{}", kinds[dice.roll(kinds.len())], 1 + dice.roll(220))
        };
        let rot = if i % 7 == 6 { dice.roll(3600) as f64 / 10.0 } else { 90.0 * dice.roll(4) as f64 };
        Printed { text, at: (15.0 + 12.0 * (i % 20) as f64, 15.0 + 12.0 * (i / 20) as f64), rot, layer: Layer::ALL[i % 2] }
    };
    (0..count).map(one).collect()
}

fn plotted(texts: &[Printed]) -> Option<[String; 2]> {
    let mut board = String::from(
        "(kicad_pcb (version 20221018) (generator pcbnew) (general (thickness 1.6)) (paper \"A3\")\n (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) \
         (36 \"B.SilkS\" user \"B.Silkscreen\") (37 \"F.SilkS\" user \"F.Silkscreen\") (44 \"Edge.Cuts\" user))\n (setup (pad_to_mask_clearance 0)) (net 0 \"\")\n",
    );
    let mut dice = Dice::new(9);
    for (i, t) in texts.iter().enumerate() {
        let size = [0.8, 1.0, 1.0, 1.27, 1.5][dice.roll(5)];
        let (layer, mirror) = if t.layer == Layer::Top { ("F.SilkS", "") } else { ("B.SilkS", " (justify mirror)") };
        let _ = writeln!(
            board,
            " (gr_text \"{}\" (at {} {} {}) (layer \"{layer}\") (tstamp 00000000-0000-0000-0000-{i:012}) (effects (font (size {size} {size}) (thickness {})){mirror}))",
            t.text,
            t.at.0,
            t.at.1,
            t.rot,
            size * 0.15
        );
    }
    board.push(')');
    let dir = scratch("silk");
    let file = dir.join("texts.kicad_pcb");
    std::fs::write(&file, board).unwrap();
    let run = Command::new("kicad-cli")
        .args(["pcb", "export", "gerbers", "--no-protel-ext", "--layers", "F.SilkS,B.SilkS", "-o"])
        .arg(format!("{}/", dir.display()))
        .arg(&file)
        .output()
        .ok()?;
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    Some(["F", "B"].map(|s| std::fs::read_to_string(dir.join(format!("texts-{s}_Silkscreen.gbr"))).unwrap()))
}

#[test]
fn designators_in_the_font_of_kicad() {
    let texts = texts(400);
    let Some(files) = plotted(&texts) else {
        println!("KiCad is not installed: nothing compared");
        return;
    };
    let (mut right, mut wrong) = (0, Vec::new());
    for (layer, file) in Layer::ALL.into_iter().zip(&files) {
        for w in read(&gerber::read(file), layer) {
            assert!(!w.exact, "{w:?} is no letter of ours");
            let Some(name) = designator(&w) else { continue };
            // KiCad counts y downwards.
            let near = |t: &&Printed| t.layer == layer && (t.at.0 - w.at.0).hypot(-t.at.1 - w.at.1) < 1.0;
            match texts.iter().find(near) {
                Some(t) if t.text == name => right += 1,
                Some(t) => wrong.push(format!("{} at {} was read as {name}: {:?}", t.text, t.rot, w.readings)),
                None => wrong.push(format!("nothing is written where {name} was read: {w:?}")),
            }
        }
    }
    let all = texts
        .iter()
        .filter(|t| t.text.starts_with(|c: char| c.is_ascii_uppercase()) && t.text.ends_with(|c: char| c.is_ascii_digit()))
        .count();
    println!("{right} of {all} designators read right, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(right * 2 > all, "only {right} of {all} were read");
}
