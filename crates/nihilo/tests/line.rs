//! Many boards of one kind on one line, in machines of machines: what whoever builds it gets for each of them.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

const TILE: &str = r#"
use passive
use connector/jst-xh
use switch/dip
use world/bench-supply
device Tile {
    brief "One piece of the wall"
    net GND ground
    net V 5V
    net LINE
    in: Xh3
    out: Xh3
    in.P1 -- V -- out.P1
    in.P2 -- GND -- out.P2
    in.P3 -- LINE -- out.P3
    LINE -- rl: Res(100k) -- GND
    addr: Dip4
    addr.A1 -- r1: Res(10k) -- V
    addr.A2 -- r2: Res(10k) -- V
    addr.A3 -- r3: Res(10k) -- V
    addr.A4 -- r4: Res(10k) -- V
    addr.B1 -- GND
    addr.B2 -- GND
    addr.B3 -- GND
    addr.B4 -- GND
    harness { psu: BenchSupply; psu.P -- in.P1; psu.N -- GND }
    limits { supply-current 20mA }
    board { size 40mm x 30mm }
}
scenario on for 10ms { expect volts V 4.5V..5.5V from 1ms; expect volts LINE 0V..5.5V }
"#;
const ROW: &str = r#"
use tile
machine Row {
    note "The rail is cut last."
    link rail { box 400mm x 40mm x 5mm; mass 1kg }
    repeat n 1..3 { tile$n: Tile { on rail at $n*80mm-160mm 0mm 5mm; mass 12g; without psu } }
    repeat n 1..2 { cable c$n from tile$n/out to tile$n+1/in { length 120mm; section 0.25mm2 } }
    fed tile1/V
    limits { quantity 1 }
}
"#;
/// The second tile of the second row has the address 0, which nobody sets.
const WALL: &str = r#"
use row tile
machine Wall {
    brief "Seven tiles on one line"
    note "Two people carry it."
    link wall { box 1000mm x 200mm x 5mm; mass 3kg }
    head: Tile { on wall at -400mm 0mm 5mm; mass 12g; with psu; set addr.number 9 }
    row1: Row { on wall at 0mm -50mm 5mm; set tile1/addr.number 1; set tile2/addr.number 2; set tile3/addr.number 3 }
    row2: Row { on wall at 0mm 50mm 5mm; set tile1/addr.number 4; set tile3/addr.number 6 }
    cable first from head/out to row1/tile1/in { length 300mm; section 0.25mm2 }
    cable next from row1/tile3/out to row2/tile1/in { length 300mm; section 0.25mm2 }
    limits { quantity 1 }
}
"#;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-line-{name}-{}", std::process::id())));
        let put = |at: &str, manifest: &str, source: &str| {
            std::fs::create_dir_all(dir.0.join(at).join("hw")).unwrap();
            std::fs::write(dir.0.join(at).join("nihilo.toml"), manifest).unwrap();
            std::fs::write(dir.0.join(at).join("hw/main.nhl"), source).unwrap();
        };
        put("tile", "[device]\nname = \"tile\"\n", TILE);
        put("row", "[machine]\nname = \"row\"\n[machine.devices]\ntile = \"../tile\"\n", ROW);
        put("", "[machine]\nname = \"wall\"\n", WALL);
        dir
    }
    fn run(&self, args: &[&str]) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("--json").args(args).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join("build").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }
}

/// The labels of a page, each as the text that is read on it.
fn labels(page: &str) -> Vec<String> {
    let text = |html: &str| {
        let parts = html.split('<').map(|p| p.split_once('>').map_or(p, |(_, text)| text).trim());
        parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" | ")
    };
    page.split("<section").skip(1).map(|s| text(&format!("<section{}", s.split("</section>").next().unwrap()))).collect()
}

/// One for each board: what it is called, where it goes, what is set on it, and what is plugged in.
#[test]
fn every_board_has_a_label() {
    let dir = Dir::new("labels");
    let v = dir.run(&["solids"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let page = dir.read("solids/labels.html");
    let all = labels(&page);
    assert_eq!(all.len(), 7, "{all:#?}");
    assert_eq!(
        all[3],
        "row2/tile1 | row/tile | On row2/rail, at -80 0 5 mm | SW1 (addr) number: | 4 | \
         3 ON, the others off | \
         J1 (in): cable next to row1/tile3, J2 (out) | J2 (out): cable row2/c1 to row2/tile2, J1 (in)",
        "{all:#?}"
    );
    // What nobody sets stays as it comes, and the label says so as well.
    assert!(all[4].starts_with("row2/tile2 | row/tile |") && all[4].contains("number: | 0 | all off |"), "{all:#?}");
    // No page of its own language without a table; with one, what the package knows in Chinese needs no line in it.
    let words = dir.read("solids/words.csv");
    assert!(!words.contains("levers"), "{words}");
    let table = words
        .replace("\"On {link}, at {place} mm\",", "\"On {link}, at {place} mm\",\"装在 {link}，位置 {place} mm\"")
        .replace("{here}: cable {cable} to {there},", "{here}: cable {cable} to {there},{here}：线 {cable} 接到 {there}");
    std::fs::write(dir.0.join("words.zh.csv"), table).unwrap();
    dir.run(&["solids", "--words", "words.zh.csv"]);
    let all = labels(&dir.read("solids/labels.zh.html"));
    assert!(all[3].contains("装在 row2/rail，位置 -80 0 5 mm") && all[3].contains("| 3 拨到 ON，其余拨到 OFF |"), "{all:#?}");
    assert!(all[3].contains("J1 (in)：线 next 接到 row1/tile3, J2 (out)"), "{all:#?}");
}

/// A spreadsheet has a column for each thing that is set by hand, and the package holds the labels.
#[test]
fn the_package_says_which_board_has_which_address() {
    let dir = Dir::new("package");
    let v = dir.run(&["fab"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let units = dir.read("fab/units.csv");
    let lines: Vec<&str> = units.lines().collect();
    assert!(lines[0].ends_with(",Firmware,Macros,Set addr.number"), "{units}");
    assert_eq!(
        lines[1..].iter().map(|l| l.rsplit(',').next().unwrap()).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "0", "6", "9"],
        "{units}"
    );
    assert_eq!(labels(&dir.read("fab/labels.html")).len(), 7);
    let order = dir.read("fab/order.md");
    assert!(order.contains("`labels.html`"), "{order}");
    // What the source tells, and once what the rows in it tell.
    assert!(order.contains("## What the designer says\n\n- Two people carry it.\n- The rail is cut last.\n\n"), "{order}");
    // Said once, not once for each board.
    assert_eq!(order.matches("sum of the levers").count(), 1, "{order}");
    assert!(order.contains("`row2/tile1` 4, `row2/tile2` 0, `row2/tile3` 6"), "{order}");

    // Six cables of two lengths, twelve sockets of three contacts: counted by hand.
    let kinds = dir.read("fab/cable-kinds.csv");
    let rows: Vec<Vec<&str>> = kinds.lines().skip(1).map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.iter().map(|r| r[..4].to_vec()).collect::<Vec<_>>(), [["1", "4", "120", "0.48"], ["2", "2", "300", "0.6"]], "{kinds}");
    assert!(order.contains("| 1 | 4 | 120 mm | 0.48 m | P1 to P1, P2 to P2, P3 to P3, 0.25 mm2 | XHP-3 | XHP-3 |"), "{order}");
    let bought = dir.read("fab/purchase.csv");
    let line = |what: &str| bought.lines().find(|l| l.contains(what)).unwrap_or_else(|| panic!("{what}: {bought}")).to_string();
    // At least 20 housings and 100 contacts are sold.
    assert!(line("housing XHP-3").contains("12 x cables,12,20,0.528,"), "{bought}");
    assert!(line("contact SXH-001T").contains("36 x cables,36,100,1.16,"), "{bought}");
    // Three wires of 1.08 m in all, of a kind that nobody has named.
    assert!(line("wire of 0.25 mm2").contains("cables,4,4,,"), "{bought}");
    assert!(order.contains("That sum lacks parts without a price in their package: wire of 0.25 mm2, by the metre"), "{order}");
    let cost: Value = serde_json::from_str(&dir.read("fab/report/cost.json")).unwrap();
    let sum = |v: &Value, key: &str| v.as_array().unwrap().iter().map(|x| x[key].as_f64().unwrap_or(0.0)).sum::<f64>();
    let yours: Vec<Value> = cost["parts"].as_array().unwrap().iter().filter(|p| p["by_assembler"] == false).cloned().collect();
    let all = sum(&cost["orders"], "work_usd") + sum(&cost["orders"], "parts_usd") + sum(&Value::from(yours), "usd");
    assert!((all - cost["usd"].as_f64().unwrap()).abs() < 1e-9, "{cost:#}");

    // The board as the factory makes it, with its sockets marked.
    let page = dir.read("fab/wiring.html");
    assert_eq!(page.matches("data:image/png;base64,").count(), 1, "{}", page.len());
    let marks = page.split("class=\"mark\"").skip(1).map(|s| s.split(['>', '<']).nth(1).unwrap()).collect::<Vec<_>>();
    assert_eq!(marks, ["J1", "J2", "SW1"]);

    // Whoever says what the cable is and what a metre costs has it in the sum.
    let file = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, source.replace("length 300mm;", "length 300mm; bought \"LiYY 3 x 0.25\" 0.5USD;")).unwrap();
    // The whole package in another language, for whoever puts it together.
    std::fs::write(dir.0.join("words.zh.csv"), "english,translation\nWiring of {what},{what} 的接线\n").unwrap();
    let v = dir.run(&["fab", "--words", "words.zh.csv"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert!(
        dir.read("fab/wiring.zh.html").contains("<h1>wall 的接线</h1>")
            && dir.read("fab/labels.zh.html").contains("3 拨到 ON，其余拨到 OFF")
    );
    assert!(dir.read("fab/words.csv").contains("Wiring of {what},{what} 的接线"));
    let bought = dir.read("fab/purchase.csv");
    assert!(bought.lines().any(|l| l.contains("LiYY 3 x 0.25") && l.contains("cables,1,1,0.5,")), "{bought}");
    assert!(bought.lines().any(|l| l.contains("wire of 0.25 mm2") && l.contains("cables,2,2,,")), "{bought}");
}

/// Whoever flashes sixty boards wants one file, not sixty that are the same.
#[test]
fn boards_with_the_same_program_share_its_file() {
    let dir = Dir::new("program");
    let tip = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever/tip");
    for file in ["nihilo.toml", "hw/main.nhl", "fw/main.c"] {
        let to = dir.0.join("tip").join(file);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(format!("{tip}/{file}"), to).unwrap();
    }
    let source = "use tip\nmachine Wall {\n    link wall { box 1000mm x 200mm x 5mm; mass 3kg }\n    \
                  repeat n 1..2 { plain$n: Tip { on wall at $n*50mm 0mm 5mm; mass 12g; with bench } }\n    \
                  repeat n 1..3 { seven$n: Tip(NUMBER: 7) { on wall at $n*50mm 50mm 5mm; mass 12g; with bench } }\n    \
                  eight: Tip(NUMBER: 8) { on wall at 0mm 0mm 5mm; mass 12g; with bench }\n    limits { quantity 1 }\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = dir.run(&["fab"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let firmware = dir.0.join("build/fab/firmware");
    let mut files: Vec<String> = std::fs::read_dir(&firmware)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".bin"))
        .collect();
    files.sort();
    assert_eq!(files, ["eight.bin", "tip-NUMBER-7.bin", "tip.bin"]);
    let read = |file: &str| std::fs::read(dir.0.join("build/fab").join(file)).unwrap();
    assert_eq!(read("firmware/tip.bin"), read("devices/tip/firmware/lever-tip.bin"));
    assert_ne!(read("firmware/tip-NUMBER-7.bin"), read("firmware/tip.bin"));
    let units = dir.read("fab/units.csv");
    assert_eq!(units.matches("firmware/tip-NUMBER-7.bin,NUMBER=7").count(), 3, "{units}");
    assert_eq!(units.matches("firmware/tip.bin,").count(), 2, "{units}");
    let order = dir.read("fab/order.md");
    for line in [
        "| 2 units: plain1, plain2 | `firmware/tip.bin` | none: the same file as in its package |",
        "| 3 units: seven1, seven2, seven3 | `firmware/tip-NUMBER-7.bin` | NUMBER=7 |",
        "| eight | `firmware/eight.bin` | NUMBER=8 |",
    ] {
        assert!(order.contains(line), "{line}\n{order}");
    }
}

/// A board without holes for screws sits in the rails of a carrier: the source says so, and the sheet says it to whoever builds it.
#[test]
fn a_board_is_held_by_what_the_source_says() {
    let dir = Dir::new("held");
    let steps = |second: &str| {
        let source = format!(
            "use tile\nsolid Cradle {{ brief \"carrier\"; material \"PLA\"; box all 90mm x 60mm x 4mm }}\nassembly Stand {{ put Cradle }}\n\
             machine Wall {{\n    link wall {{ body Stand; box 90mm x 60mm x 4mm; mass 27g }}\n    \
             tile1: Tile {{ on wall at 0mm 0mm 5mm; mass 12g; with psu; held by Cradle \"Slide it 30 mm into the two rails.\" }}\n    \
             tile2: Tile {{ on wall at 0mm 0mm 45mm; mass 12g; without psu{second} }}\n    \
             cable c1 from tile1/out to tile2/in {{ length 120mm; section 0.25mm2 }}\n    limits {{ quantity 1 }}\n}}\n"
        );
        std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
        let v = dir.run(&["solids"]);
        assert_eq!(v["ok"], true, "{v:#}");
        dir.read("solids/wiring.html")
    };
    let rails = "held by Cradle \"Slide it 30 mm into the two rails.\"";
    let all = steps(&format!("; {rails}"));
    assert!(all.contains("Put it in its place, where it is held by: carrier. Slide it 30 mm into the two rails."), "{all}");
    assert!(!all.contains("nobody has said what holds it"), "{all}");
    // Of the one that nobody says it of, it is still told.
    let one = steps("");
    assert!(one.contains("Put tile1 in place, where this holds it: carrier. Slide it 30 mm into the two rails."), "{one}");
    assert!(one.contains("nobody has said what holds it"), "{one}");
}

/// What the source puts together and no link of the machine has gets its steps, its pictures and its words as well.
#[test]
fn what_stands_beside_a_machine_is_put_together_too() {
    let dir = Dir::new("beside");
    let source = "use tile\nsolid Panel { brief \"panel\"; material \"PLA\"; box all 90mm x 60mm x 4mm }\n\
                  assembly Frame { brief \"frame\"; put Panel as low; put Panel as high at 0mm 0mm 4mm glued }\n\
                  assembly Hood { brief \"fume hood\"; put Frame; put Panel as lid at 0mm 0mm 8mm glued }\nassembly Stand { brief \"stand\"; put Panel }\n\
                  machine Wall {\n    link wall { body Stand; box 90mm x 60mm x 4mm; mass 27g }\n    tile1: Tile { on wall at 0mm 0mm 5mm; mass 12g }\n    limits { quantity 1 }\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = dir.run(&["solids"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let page = dir.read("solids/steps.html");
    let at = |text: &str| page.find(text).unwrap_or_else(|| panic!("no {text}"));
    assert!(at("<h2>stand</h2>") < at("Put together apart: no moving part of the machine has it"));
    assert!(at("Put together apart") < at("<h2>frame</h2>") && at("<h2>frame</h2>") < at("<h2>fume hood</h2>"));
    assert_eq!(page.matches("<img").count(), 5, "one picture for each step");
    let words = dir.read("solids/words.csv");
    assert!(["fume hood", "frame", "stand", "Put together apart"].iter().all(|w| words.contains(w)), "{words}");
    // On the sheet of the hood alone they are there, too.
    assert!(dir.read("solids/Hood.md").contains("steps/Hood-2.png"));
}

/// Thirty boards in a row and three that hang on the last: one picture that shows who is joined to whom without drawing each, and one step
/// for all boards of a kind.
#[test]
fn a_long_line_is_drawn_short_and_told_once() {
    let dir = Dir::new("wiring");
    let source = "use tile\nmachine Wall {\n    link wall { box 3000mm x 200mm x 5mm; mass 3kg }\n    \
                  tile1: Tile { on wall at 0mm 0mm 5mm; mass 12g; with psu; set addr.number 1 }\n    \
                  repeat n 2..30 { tile$n: Tile { on wall at $n*80mm-1280mm 50mm 5mm; mass 12g; without psu } }\n    \
                  repeat n 1..2 { spur$n: Tile { on wall at $n*80mm 0mm 5mm; mass 12g; without psu } }\n    \
                  repeat n 1..29 { cable c$n from tile$n/out to tile$n+1/in { length 120mm; section 0.25mm2 } }\n    \
                  cable s1 from tile30/out to spur1/in { length 500mm; section 0.25mm2 }\n    \
                  cable s2 from spur1/out to spur2/out { length 700mm; section 0.25mm2 }\n    limits { quantity 1 }\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = dir.run(&["solids"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let page = dir.read("solids/wiring.html");
    let svg = page.split("<svg").nth(1).and_then(|s| s.split("</svg>").next()).unwrap();
    let text = labels(&format!("<section{svg}</section>")).concat();
    // The first, the last, how many there are between them, and each of the two behind.
    assert_eq!(svg.matches("<rect").count(), 4, "{svg}");
    for said in [
        "tile1 | ",
        "tile30 | ",
        "28 more: tile2 to tile29",
        "29 cables c1 to c29, 120 mm",
        "spur1 | ",
        "spur2 | ",
        "s1, 500 mm: J2 (out) to J1 (in)",
        "s2, 700 mm: J2 (out) to J2 (out)",
    ] {
        assert!(text.contains(said), "{said}\n{text}");
    }
    assert!(!text.contains("tile15"), "{text}");
    let steps: Vec<String> = page
        .split("<figure")
        .skip(1)
        .map(|s| labels(&format!("<section{}</section>", s.split("</figure>").next().unwrap())).concat())
        .collect();
    // One for the boards, one for each kind of cable.
    assert_eq!(steps.len(), 4, "{steps:#?}");
    assert!(steps[0].contains("With each of these 32 boards: spur1 to spur2, tile1 to tile30"), "{steps:#?}");
    assert!(steps[0].contains("SW1 (addr)") && steps[0].contains("no holes for screws"), "{steps:#?}");
    assert!(
        steps[1].contains("Plug in 29 cables of 120 mm")
            && steps[1].contains("c1 to c29: from J2 (out) of tile1 to J1 (in) of tile2, and so on up to tile30"),
        "{steps:#?}"
    );
    assert!(
        steps[3].contains("Plug in 1 cable of 700 mm") && steps[3].contains("s2: from J2 (out) of spur1 to J2 (out) of spur2"),
        "{steps:#?}"
    );
}

/// A line for each board, with what there is to tick on it and no more.
#[test]
fn each_board_has_a_line_to_be_signed() {
    let dir = Dir::new("record");
    dir.run(&["solids"]);
    let page = dir.read("solids/record.html");
    let rows: Vec<&str> = page.split("<tr>").skip(1).collect();
    assert_eq!(rows.len(), 8, "{page}");
    // No board has firmware, so nobody is asked for it.
    let heads: Vec<&str> = rows[0].split("<th>").skip(1).map(|h| h.split('<').next().unwrap()).collect();
    assert_eq!(
        heads,
        ["Board", "Set to", "Tested alone", "Set as said here", "Fixed", "Cables plugged in", "Works in the machine", "Who, and when"]
    );
    assert!(
        rows[4].contains("<b>row2/tile1</b></td><td class=\"name\">SW1: 4 (3 ON, the others off)</td>")
            && rows[4].matches("class=\"open\"").count() == 5,
        "{}",
        rows[4]
    );

    assert!(rows[6].contains(">SW1: 6 (2, 3 ON, the others off)<"), "{}", rows[6]);

    // A machine of one board has nobody to be confused with.
    let one = "use tile\nmachine Wall {\n    link wall { box 1000mm x 200mm x 5mm; mass 3kg }\n    only: Tile { on wall at 0mm 0mm 5mm; mass 12g; with psu }\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), one).unwrap();
    std::fs::remove_dir_all(dir.0.join("build")).unwrap();
    dir.run(&["solids"]);
    for page in ["labels", "wiring", "record"] {
        assert!(!dir.0.join(format!("build/solids/{page}.html")).exists(), "{page}");
    }
}
