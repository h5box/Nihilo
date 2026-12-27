//! What nobody has published about parts, and what was assumed instead: the rows of one table in
//! the documents, found by the parts that they mean.

use crate::explain::readable;
use nihilo_ir::Design;
use nihilo_lang::PackageInfo;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The document with the table, and the heading above it.
const DOCUMENT: &str = include_str!("../../../docs/ESTIMATES.md");
const HEADING: &str = "## Numbers nobody has published";

/// Names in words, and the packages that they mean.
const IN_WORDS: &[(&str, &[&str])] = &[
    ("ESP32-C3 with ESP-AT", &["radio/esp-at"]),
    ("LoudPiezo", &["sounder/sfn-1407"]),
    ("Lamps of 5 mm", &["led/lamp-5mm"]),
    ("OLED module", &["display/oled-096"]),
    ("Electronic paper of 2.13 inch", &["display/epaper-213"]),
    // The chip inside of a module.
    ("SX1262", &["radio/ra-01sh"]),
    ("SX1278", &["radio/ra-02"]),
    ("CAN transceivers", &["comms/can"]),
    ("RS-485 transceivers", &["comms/rs485"]),
    ("W25Q flash", &["memory/spi-flash"]),
    ("AT24C and FM24 memories", &["memory/i2c-memory"]),
    ("470 uF 25 V", &["passive/electrolytic"]),
    ("Gear motor 37D 50:1", &["motor/gearmotor-37d"]),
];

/// Many packages in words. A row about one of them alone says more.
const GROUPS: &[(&str, &[&str])] = &[
    ("Holders of `battery/`", &["battery/aa-holder", "battery/aaa-holder", "battery/coin-holder", "battery/holder-18650"]),
    (
        "Linear regulators of `power/`",
        &[
            "power/78l05",
            "power/ams1117",
            "power/ams1117-umw",
            "power/ap2112k",
            "power/ht75xx",
            "power/l78m05",
            "power/lm317",
            "power/lp5907",
            "power/me6211",
            "power/rt9013",
            "power/spx3819",
            "power/tlv702",
            "power/tlv755",
            "power/tps7a4700",
            "power/xc6206",
        ],
    ),
    (
        "Switching converters of `power/`",
        &[
            "power/ap63205",
            "power/k7805",
            "power/lm2596",
            "power/lm5146",
            "power/lm5164",
            "power/lmr14050",
            "power/lmr16030",
            "power/lmr33630",
            "power/mp1584",
            "power/mt3608l",
            "power/sy8089",
            "power/tlv62569",
            "power/tps54202",
            "power/tps5430",
            "power/tps54331",
            "power/tps54360b",
            "power/tps54560b",
            "power/tps55288",
            "power/tps563201",
            "power/tps61023",
            "power/tps61040",
            "power/tps62130",
            "power/tps63020",
            "power/tps63802",
            "power/xl1509",
        ],
    ),
];

/// One thing about many packages, said beside what is said of each.
const BESIDE: &[(&str, &[&str])] = &[(
    "Thresholds of enable pins",
    &[
        "power/ap63205",
        "power/lm5069",
        "power/lm5146",
        "power/lm5164",
        "power/lm74502",
        "power/lmr14050",
        "power/lmr16030",
        "power/lmr33630",
        "power/tps259474",
        "power/tps26600",
        "power/tps54202",
        "power/tps54331",
        "power/tps54360b",
        "power/tps54560b",
    ],
)];

struct Row {
    names: &'static str,
    /// With commands in place of documents that users do not have.
    text: String,
}

/// What a row can call a part by.
struct Known<'a> {
    package: &'a str,
    /// Its type, and the numbers under which it is ordered.
    names: Vec<&'a str>,
}

fn rows() -> impl Iterator<Item = Row> {
    let section = DOCUMENT.split_once(HEADING).map_or("", |(_, rest)| rest.split("\n## ").next().unwrap_or_default());
    let cells = section.lines().filter_map(|line| line.strip_prefix("| ")?.strip_suffix(" |")?.split_once(" | "));
    cells.skip(1).map(|(names, text)| Row { names, text: readable(text) })
}

/// Letters and digits; everything else is written now one way and now another.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether the package of a part is this one, or lies in it.
fn below(path: &str, part: &Known) -> bool {
    part.package.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether a name in a row means one thing about this part among others.
fn beside(name: &str, part: &Known) -> bool {
    BESIDE.iter().any(|(words, packages)| *words == name && packages.iter().any(|p| below(p, part)))
}

/// Whether a name in a row means this part, and how well it fits: a longer name says more.
fn fit(name: &str, part: &Known) -> Option<usize> {
    let below = |path: &str| below(path, part);
    if let Some((_, packages)) = IN_WORDS.iter().find(|(words, _)| *words == name) {
        return packages.iter().any(|p| below(p)).then_some(usize::MAX);
    }
    if let Some((_, packages)) = GROUPS.iter().find(|(words, _)| *words == name) {
        return packages.iter().any(|p| below(p)).then_some(0);
    }
    if let Some(path) = name.split('`').nth(1).filter(|p| p.contains('/')) {
        return below(path.strip_prefix("registry/").unwrap_or(path)).then_some(path.len());
    }
    let name = plain(name);
    // One maker writes SN before the numbers that all of them use.
    let begins = |n: &&str| plain(n).starts_with(&name) || plain(n).strip_prefix("sn").is_some_and(|n| n.starts_with(&name));
    part.names.iter().any(begins).then_some(name.len())
}

impl Row {
    fn names(&self) -> impl Iterator<Item = &'static str> {
        self.names.split(", ")
    }

    fn fit(&self, part: &Known) -> Option<usize> {
        self.names().filter_map(|name| fit(name, part)).max()
    }
}

/// The rows about a part: its own, and what is said of one thing in many. Where two names mean it, as `74LVC` and `74LVC1G3157`, the longer
/// one counts.
fn rows_of(rows: &[Row], part: &Known) -> Vec<usize> {
    let fits = rows.iter().enumerate().filter_map(|(i, row)| Some((row.fit(part)?, i)));
    let own = fits.max_by_key(|(how, i)| (*how, std::cmp::Reverse(*i))).map(|(_, i)| i);
    let others = rows.iter().enumerate().filter(|(_, row)| row.names().any(|name| beside(name, part))).map(|(i, _)| i);
    own.into_iter().chain(others).collect()
}

fn of_package(info: &PackageInfo) -> Vec<Known<'_>> {
    let known = |name| Known { package: &info.path, names: vec![name] };
    // Every product of a catalog can have a row of its own.
    let parts = info.parts.iter().flat_map(|p| {
        let numbers = std::iter::once(&p.source).chain(p.rows.iter().map(|(_, s)| s)).map(|s| s.mpn.as_str());
        std::iter::once(p.def.name.as_str()).chain(numbers)
    });
    let parts = parts.map(known);
    // A row can also mean a package that has only modules or drivers.
    parts.chain([Known { package: &info.path, names: Vec::new() }]).collect()
}

/// What was assumed about the parts of a package, for the end of its page.
pub fn about(info: &PackageInfo) -> String {
    let rows: Vec<Row> = rows().collect();
    let meant: BTreeSet<usize> = of_package(info).iter().flat_map(|part| rows_of(&rows, part)).collect();
    let mut s = String::new();
    for row in meant.into_iter().map(|i| &rows[i]) {
        let _ = writeln!(s, "\nassumed, since nobody has published it, or left out - {}:\n  {}", row.names, row.text);
    }
    for part in info.parts.iter().map(|p| &p.def).filter(|d| !d.assumes.is_empty()) {
        let _ = writeln!(s, "\nassumed, since nobody has published it, or left out - {}:\n  {}", part.name, part.assumes.join("\n  "));
    }
    s
}

/// The packages that say it themselves: each such part of the device, where it stands, and its sentences.
fn told(d: &Design) -> Vec<(&nihilo_ir::PartDef, Vec<&str>)> {
    let paths = |i| d.parts.iter().filter(move |p| p.def == i).map(|p| p.path.as_str());
    let rows = d.defs.iter().enumerate().map(|(i, def)| (def, paths(i).collect::<Vec<_>>()));
    rows.filter(|(def, parts)| !def.assumes.is_empty() && !parts.is_empty()).collect()
}

/// The rows about the parts of a device, each with the paths of those that it means.
fn of_device(d: &Design) -> Vec<(Row, Vec<&str>)> {
    let rows: Vec<Row> = rows().collect();
    let mut meant = vec![Vec::new(); rows.len()];
    for p in &d.parts {
        let def = &d.defs[p.def];
        for i in rows_of(&rows, &Known { package: &def.package, names: vec![&def.name, &p.source.mpn] }) {
            meant[i].push(p.path.as_str());
        }
    }
    rows.into_iter().zip(meant).filter(|(_, parts)| !parts.is_empty()).collect()
}

pub fn numbers(d: &Design) -> Value {
    let rows = of_device(d).into_iter().map(|(row, parts)| json!({ "parts": parts, "about": row.names, "assumed": row.text }));
    let own = told(d).into_iter().map(|(def, parts)| json!({ "parts": parts, "about": def.name, "assumed": def.assumes.join(" ") }));
    rows.chain(own).collect()
}

/// A section of the report; nothing if nothing was assumed.
pub fn section(d: &Design) -> String {
    let (rows, own) = (of_device(d), told(d));
    if rows.is_empty() && own.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "\n## Assumed about the parts of this device\n\nWhat no document says, and what their models leave out. \
         The simulation is no better than this.\n\n| parts | assumed |\n|---|---|\n",
    );
    for (row, parts) in &rows {
        let _ = writeln!(s, "| {} ({}) | {} |", parts.join(", "), row.names, row.text);
    }
    for (def, parts) in &own {
        let _ = writeln!(s, "| {} ({}) | {} |", parts.join(", "), def.name, def.assumes.join(" ").replace('|', "\\|"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, describe};

    fn packages() -> Vec<PackageInfo> {
        let project = Project::detached();
        project.registry.paths().map(|p| describe(&project, p).expect("a package of ours")).collect()
    }

    /// A name that means nothing is a part that was renamed, or one that nobody has any more.
    #[test]
    fn every_name_means_a_part() {
        let infos = packages();
        let parts: Vec<Known> = infos.iter().flat_map(of_package).collect();
        let rows: Vec<Row> = rows().collect();
        assert!(rows.len() > 80, "the table has moved");
        let lost: Vec<&str> =
            rows.iter().flat_map(Row::names).filter(|n| !parts.iter().any(|p| fit(n, p).is_some() || beside(n, p))).collect();
        assert!(lost.is_empty(), "no part is meant by {lost:#?}");
        let meant: BTreeSet<usize> = parts.iter().flat_map(|p| rows_of(&rows, p)).collect();
        let idle: Vec<&str> = rows.iter().enumerate().filter(|(i, _)| !meant.contains(i)).map(|(_, r)| r.names).collect();
        assert!(idle.is_empty(), "no package has the rows {idle:#?}");
    }

    #[test]
    fn the_longer_name_counts() {
        let rows: Vec<Row> = rows().collect();
        let of = |package: &str, names: Vec<&str>| rows_of(&rows, &Known { package, names }).first().map(|i| rows[*i].names);
        assert_eq!(of("mcu/esp32c3", vec!["Esp32c3Mini", "ESP32-C3-MINI-1-N4"]), Some("ESP32-C3"));
        assert_eq!(of("radio/esp-at", vec!["EspAt", "ESP32-C3-MINI-1-N4"]), Some("ESP32-C3 with ESP-AT"));
        assert!(of("analog/multiplexer", vec!["Switch3157", "SN74LVC1G3157DBVR"]).is_some_and(|n| n.contains("CD4051B")));
        assert!(of("logic/gate", vec!["And2", "SN74LVC1G08DBVR"]).is_some_and(|n| n.contains("TXS")));
        assert_eq!(of("passive", vec!["Res", "0402WGF1001TCE"]), None);
    }

    /// Whoever looks at a part reads all that is said of it, also what fourteen of them have in common.
    #[test]
    fn what_many_have_in_common_stands_beside() {
        let rows: Vec<Row> = rows().collect();
        let of =
            |package: &str, names: Vec<&str>| rows_of(&rows, &Known { package, names }).iter().map(|i| rows[*i].names).collect::<Vec<_>>();
        let [own, both] = of("power/lm5069", vec!["Lm5069", "LM5069MM-2/NOPB"])[..] else { panic!("two rows") };
        assert!(own.contains("LM5069") && both == "Thresholds of enable pins", "{own}, {both}");
        assert_eq!(of("power/ap63205", vec!["Ap63205"]), ["Switching converters of `power/`", "Thresholds of enable pins"]);
        assert_eq!(of("power/mp1584", vec!["Mp1584"]).len(), 1);
    }

    /// A package may say it itself, as those do that are written from tables: `explain` has a line for each sentence, the report a row.
    #[test]
    fn a_package_says_it_itself() {
        let mut project = Project::detached();
        let part = "package \"1.0.0\"\npart Lump {\nclass other\nbrief \"x\"\npin 1 A passive\nassumes \"Its weight is an estimate.\"\n\
                    assumes \"Left out: its smell.\"\nsource { maker \"m\"; mpn \"Lump-1\"; lcsc \"C1\"; cpl 90deg guessed }\n\
                    footprint \"f\" { pad 1 rect 1mm x 1mm at 0mm 0mm }\nbody 1mm x 1mm x 1mm color \"#202020\"\n}";
        let files = [("package.nhl".to_string(), part.as_bytes().into())].into();
        project.registry.insert(nihilo_lang::Package { path: "lump".into(), files });
        project.overlay.insert("hw/main.nhl".into(), "use lump\ndevice T {\nnet GND ground\na: Lump\na.A -- GND\n}".into());
        let d = nihilo_lang::compile(&project).design.expect("a device");
        assert_eq!(numbers(&d), json!([{ "parts": ["a"], "about": "Lump", "assumed": "Its weight is an estimate. Left out: its smell." }]));
        assert!(section(&d).contains("| a (Lump) | Its weight is an estimate. Left out: its smell. |"));
        let info = describe(&project, "lump").unwrap();
        assert!(about(&info).contains("left out - Lump:\n  Its weight is an estimate.\n  Left out: its smell."), "{}", about(&info));
        assert_eq!(d.parts[0].source.cpl.unwrap().proof, nihilo_ir::CplProof::Guessed);
    }

    /// The report has the rows of the parts that are there, and no others.
    #[test]
    fn only_what_is_there() {
        let of = |parts: &str| {
            let mut project = Project::detached();
            let source = format!("use sensor/sht40, power/ap2112k, passive\ndevice T {{\nnet V3 3.3V\nnet GND ground\n{parts}\n}}");
            project.overlay.insert("hw/main.nhl".into(), source);
            nihilo_lang::compile(&project).design.expect("a device")
        };
        let d = of("air: Sht40\nair.VDD -- V3\nair.VSS -- GND\nV3 -- a: Res(10k) -- air.SDA\nV3 -- b: Res(10k) -- air.SCL");
        assert_eq!(numbers(&d).as_array().map(Vec::len), Some(1));
        assert_eq!(numbers(&d)[0]["parts"], json!(["air"]));
        let text = section(&d);
        assert!(text.contains("| air (SHT40) | the heater") && !text.contains("AP2112K"), "{text}");
        assert_eq!(section(&of("V3 -- a: Res(10k) -- GND")), "");
    }
}
