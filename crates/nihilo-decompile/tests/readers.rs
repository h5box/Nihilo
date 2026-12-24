//! The readers of Gerber and drill files, one feature of the formats at a time,
//! against gerbonara and gerbv.

mod common;

use common::{drilled, python, rings, scratch};
use nihilo_decompile::{excellon, gerber};
use nihilo_geom::{area, bounds, subtract};
use nihilo_ir::Polygon;
use serde_json::{Value, json};

const HEAD: &str = "%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\nG75*\n";

/// What a referee is known to see differently, and why it is not right.
const REFEREE_WRONG: &[(&str, &str, &str)] = &[
    ("deprecated", "gerbonara", "wants the unit before the first aperture"),
    ("two-in-one", "gerbonara", "wants one definition per pair of percent signs"),
    ("broken-lines", "gerbonara", "does not join lines"),
    ("metric-leading", "gerbonara", "asks for the number of digits, which Excellon 2 fixes to 3.3"),
    ("metric-trailing", "gerbonara", "the same"),
    ("tools-in-the-program", "gerbonara", "assumes 2.5 digits"),
    ("routed", "gerbv", "does not draw routed slots"),
    ("routed-arc", "gerbv", "the same"),
    ("incremental", "gerbonara", "does not know G91"),
    ("pattern", "gerbonara", "does not know repeated patterns"),
    ("pattern", "gerbv", "the same"),
    ("macro-arithmetic", "gerbv", "does not know parentheses"),
    ("macro-primitives", "gerbonara", "fails on moires"),
    ("macro-lower-left", "gerbonara", "does not know primitive 22"),
    ("macro-hole", "gerbonara", "is asked for pieces here, and those of a macro also clear what lies below"),
    ("step-and-repeat", "gerbonara", "draws only the first step"),
    ("rectangular-pen", "gerbonara", "rounds the ends"),
    ("block", "gerbonara", "does not know aperture blocks"),
    ("block", "gerbv", "the same"),
    ("transformed", "gerbonara", "ignores LM, LR and LS"),
    ("transformed", "gerbv", "the same"),
];

fn gerbers() -> Vec<(&'static str, String)> {
    let body = |text: &str| format!("{HEAD}{text}M02*\n");
    vec![
        ("units-inch", "G04 Title: a (b)*\n%FSLAX24Y24*%\n%MOIN*%\n%LPD*%\n%ADD10C,0.0394*%\n%ADD11R,0.05X0.03*%\nG54D10*\nX1000Y1000D02*\nX2000D01*\nY2000D01*\nG54D11*\nX3000Y1500D03*\nX3000Y2500D03*\nM02*\n".into()),
        ("trailing-omitted", "%FSTAX23Y23*%\n%MOIN*%\n%ADD10C,0.02*%\nD10*\nX001Y001D02*\nX0015Y00125D01*\nX00175D01*\nX002Y-0005D03*\nM02*\n".into()),
        ("incremental", "%FSLIX33Y33*%\n%MOMM*%\n%ADD10C,0.5*%\nD10*\nX1000Y1000D02*\nX2000D01*\nY2000D01*\nX-1000Y-1000D01*\nX5000Y0D03*\nM02*\n".into()),
        ("deprecated", "G04 old codes*\n%FSLAX23Y23*%\n%ADD10C,0.02*%\n%ADD11C,0.05*%\nG70*\nG90*\nG01*\nG54D10*\nX100Y100D02*\nX200Y100D01*\nX200Y200*\nX100Y200*\nX100Y100*\nG91*\nX50Y50D02*\nX50D01*\nG90*\nG54D11*\nG55X300Y300D03*\nM02*\n".into()),
        ("two-in-one", "%FSLAX24Y24*MOIN*%\n%ADD10C,0.02*ADD11R,0.05X0.02*%\nG01*D10*X1000Y1000D02*X2000Y1000D01*D11*X1500Y2000D03*M02*".into()),
        ("broken-lines", "%FSLAX24Y24*%%MOIN*%%ADD10C,0.02*%G01*D10*X1000\nY1000\nD02*X2000\r\nY1000D01*\nM02*".into()),
        ("apertures", body("%ADD10C,1*%\n%ADD11R,2X1*%\n%ADD12O,2X1*%\n%ADD13O,1X2*%\n%ADD14P,2X3*%\n%ADD15P,2X6X15*%\n%ADD16P,2X12X-7.5*%\nD10*\nX1000000Y1000000D03*\nD11*\nX4000000Y1000000D03*\nD12*\nX7000000Y1000000D03*\nD13*\nX10000000Y1000000D03*\nD14*\nX1000000Y4000000D03*\nD15*\nX4000000Y4000000D03*\nD16*\nX7000000Y4000000D03*\n")),
        ("apertures-with-holes", body("%ADD10C,2X1*%\n%ADD11R,2X2X1.2*%\n%ADD12O,3X2X0.8*%\n%ADD13P,2X5X10X1*%\nD10*\nX1000000Y1000000D03*\nD11*\nX5000000Y1000000D03*\nD12*\nX9000000Y1000000D03*\nD13*\nX1000000Y5000000D03*\n")),
        ("arcs-multi", body("%ADD10C,0.3*%\nD10*\nX5000000Y0D02*\nG03*\nX0Y5000000I-5000000J0D01*\nG02*\nX-5000000Y0I0J-5000000D01*\nX5000000Y0I5000000J0D01*\nX20000000Y0D02*\nG03*\nX20000000Y0I-3000000J0D01*\nG02*\nX17000000Y3000000I-3000000J0D01*\n")),
        ("arcs-single", "%FSLAX33Y33*%\n%MOMM*%\n%ADD10C,0.2*%\nG74*\nD10*\nX2000Y0D02*\nG03*\nX0Y2000I2000J0D01*\nX-2000Y0I0J2000D01*\nX0Y-2000I2000J0D01*\nX2000Y0I0J2000D01*\nG01*\nX8000Y0D02*\nG02*\nX6000Y-2000I2000J0D01*\nX4000Y0I0J2000D01*\nX6000Y2000I2000J0D01*\nX8000Y0I0J2000D01*\nX12000D02*\nG03*\nX11414Y1414I2000J0D01*\nM02*\n".into()),
        ("macro-roundrect", body("%AMRoundRect*\n0 Rectangle with rounded corners*\n0 $1 Rounding radius*\n4,1,4,$2,$3,$4,$5,$6,$7,$8,$9,$2,$3,0*\n1,1,$1+$1,$2,$3*\n1,1,$1+$1,$4,$5*\n1,1,$1+$1,$6,$7*\n1,1,$1+$1,$8,$9*\n20,1,$1+$1,$2,$3,$4,$5,0*\n20,1,$1+$1,$4,$5,$6,$7,0*\n20,1,$1+$1,$6,$7,$8,$9,0*\n20,1,$1+$1,$8,$9,$2,$3,0*%\n%ADD10RoundRect,0.25X-0.6X0.35X-0.6X-0.35X0.6X-0.35X0.6X0.35X0*%\nD10*\nX1000000Y1000000D03*\n")),
        ("macro-eagle", body("%AMOC8*\n5,1,8,0,0,1.08239X$1,22.5*\n%\n%ADD10OC8,1.5*%\nD10*\nX1000000Y1000000D03*\n")),
        ("macro-arithmetic", body("%AMSUM*\n$3=$1/2-$2*\n$4=($1+$2)x0.5*\n21,1,$1,$2,0,0,0*\n1,1,$2X2,-$3,$4*\n1,0,$2,-$3,$4*\n%\n%ADD10SUM,3X0.7*%\nD10*\nX1000000Y1000000D03*\n")),
        ("macro-primitives", body("%AMALL*20,1,0.3,0,0,2,1,15*21,1,1,0.5,-2,0,30*4,1,3,0,2,1,3,-1,3,0,2,10*5,1,5,-3,-3,1.5,0*1,1,1,3,-3,0*%\n%AMTHERMAL*7,0,0,3,2,0.4,30*%\n%AMRINGS*6,0,0,4,0.3,0.4,3,0.1,5,0*%\n%ADD10ALL*%\n%ADD11THERMAL*%\n%ADD12RINGS*%\nD10*\nX0Y0D03*\nD11*\nX8000000Y0D03*\nD12*\nX15000000Y0D03*\n")),
        ("macro-lower-left", body("%AMLL*22,1,1.5,0.5,0.2,0.3,20*2,1,0.2,-1,0,-2,1,0*%\n%ADD10LL*%\nD10*\nX1000000Y1000000D03*\n")),
        ("macro-hole", body("%AMRING*1,1,2,0,0*1,0,1,0.3,0*21,1,0.2,0.2,0.3,0,0*%\n%ADD10RING*%\n%ADD11C,0.4*%\nD11*\nX0Y1000000D02*\nX3000000Y1000000D01*\nD10*\nX1000000Y1000000D03*\n")),
        ("region", body("G36*\nX0Y0D02*\nX4000000Y0D01*\nX4000000Y3000000D01*\nX0Y3000000D01*\nX0Y0D01*\nX6000000Y0D02*\nX6000000Y3000000D01*\nG02*\nX8000000Y1000000I0J-2000000D01*\nG01*\nX6000000Y0D01*\nG37*\n")),
        ("region-cut-in", body("G36*\nX0Y0D02*\nX5000000Y0D01*\nX5000000Y5000000D01*\nX0Y5000000D01*\nX0Y2000000D01*\nX1000000Y2000000D01*\nX1000000Y4000000D01*\nX4000000Y4000000D01*\nX4000000Y1000000D01*\nX1000000Y1000000D01*\nX1000000Y2000000D01*\nX0Y2000000D01*\nX0Y0D01*\nG37*\n")),
        ("region-open", body("G36*\nX0Y0D02*\nX4000000Y0D01*\nX4000000Y3000000D01*\nX0Y3000000D01*\nX5000000Y0D02*\nX7000000Y1000000D01*\nX5000000Y3000000D01*\nG37*\n")),
        ("region-redundant-moves", body("G36*\nX0Y0D02*\nX4000000Y0D01*\nX4000000Y0D02*\nX4000000Y3000000D01*\nX0Y3000000D01*\nX0Y0D01*\nG37*\n")),
        ("polarity", body("%ADD10C,1*%\n%ADD11R,4X4*%\nD11*\nX2000000Y2000000D03*\n%LPC*%\nD10*\nX1000000Y1000000D03*\nX0Y3000000D02*\nX4000000Y3000000D01*\nG36*\nX2000000Y1000000D02*\nX3000000Y1000000D01*\nX3000000Y2000000D01*\nX2000000Y1000000D01*\nG37*\n%LPD*%\n%ADD12C,0.4*%\nD12*\nX1000000Y1000000D03*\nX0Y3000000D02*\nX4000000Y3000000D01*\n")),
        ("step-and-repeat", body("%ADD10C,1*%\n%ADD11C,0.5*%\n%SRX3Y2I2.5J3*%\nD10*\nX0Y0D03*\nX0Y0D02*\nX1000000Y1000000D01*\n%LPC*%\nD11*\nX0Y0D03*\n%LPD*%\n%SR*%\nD10*\nX9000000Y0D03*\n")),
        ("block", body("%ADD10C,1*%\n%ADD11C,0.5*%\n%ABD12*%\nD10*\nX0Y0D03*\nX2000000Y0D03*\nX0Y0D02*\nX2000000Y1000000D01*\n%LPC*%\nD11*\nX0Y0D03*\n%LPD*%\n%AB*%\nD12*\nX0Y0D03*\nX5000000Y0D03*\n%LR90*%\nX0Y5000000D03*\n%LR0*%\n%LMX*%\nX8000000Y5000000D03*\n%LMN*%\n%LS0.5*%\nX12000000Y0D03*\n")),
        ("transformed", body("%AMFLAG*4,1,4,0,0,2,0,2,0.5,1,1,0,0,0*%\n%ADD10FLAG*%\n%ADD11O,2X1*%\nD10*\nX0Y0D03*\n%LMX*%\nX5000000Y0D03*\n%LMY*%\nX10000000Y0D03*\n%LMXY*%\nX15000000Y0D03*\n%LMN*%\n%LR30*%\nX0Y5000000D03*\n%LMX*%\nX5000000Y5000000D03*\n%LMN*%\n%LS1.5*%\nX10000000Y5000000D03*\nD11*\nX15000000Y5000000D03*\n")),
        ("rectangular-pen", body("%ADD10R,1X0.5*%\nD10*\nX0Y0D02*\nX3000000Y0D01*\nX5000000Y2000000D01*\nX5000000Y4000000D01*\n")),
        ("names", "%TF.FileFunction,Copper,L1,Top*%\n%TF.Part,a\\u002Cb*%\nG04 #@! TF.FilePolarity,Positive*\nG04 100% sure*\n%INA board*%\n%IPPOS*%\n%ASAXBY*%\n%MIA0B0*%\n%OFA0B0*%\n%SFA1.0B1.0*%\n%IR0*%\n%FSLAX24Y24*%\n%MOIN*%\n%LNtop*%\n%SRX1Y1I0J0*%\n%TA.AperFunction,ViaPad*%\n%ADD10C,0.05*%\n%TD*%\n%TO.N,GND*%\nD10*\nX1000Y1000D03*\n%TD*%\nM02*\n".into()),
    ]
}

fn drills() -> Vec<(&'static str, String)> {
    let tools = "T01C0.8\nT02C1.2\n%\nG05\n";
    vec![
        ("metric-decimal", format!("M48\nMETRIC\n{tools}T01\nX1.0Y2.0\nX3.5\nY-1.25\nT02\nX5.0Y5.0\nM30\n")),
        ("metric-leading", format!("M48\nMETRIC,TZ\n{tools}T01\nX1000Y2000\nX3500\nY-1250\nT02\nX15000Y5000\nT00\nM30\n")),
        ("metric-trailing", format!("M48\nMETRIC,LZ\n{tools}T01\nX001Y002\nX0035\nY-00125\nT02\nX015Y005\nM30\n")),
        ("inch-leading", "%\nM48\nM72\nT01C0.0236\nT02C0.0400\n%\nT01\nX1234Y5678\nX1334\nT02\nX10000Y10000\nM30\n".into()),
        ("inch-trailing", "M48\nINCH,LZ\nT1C.02F200S100\nT2F200S100C.05\n%\nT1\nX001Y002\nX0015\nT2\nX0125Y0125\nM30\n".into()),
        ("inch-all-zeros", "M48\nINCH\nT1C0.0591\n%\nG90\nG05\nT1\nX058563Y-043012\nX058563Y-042012G85X059547Y-042012\nM30\n".into()),
        ("tools-in-the-program", "%\nG90\nM72\nT01C0.030\nX10000Y10000\nX11000Y10000\nT02C0.050\nX10000Y12000\nM30\n".into()),
        ("slots", format!("M48\nMETRIC\n{tools}T01\nX1.0Y1.0G85X4.0Y1.0\nX6.0Y1.0G85X6.0Y3.0\nX8.0Y1.0\nM30\n")),
        ("routed", format!("M48\nMETRIC\n{tools}T01\nG00X1.0Y1.0\nM15\nG01X4.0Y1.0\nX4.0Y3.0\nM16\nG05\nT02\nX8.0Y1.0\nM30\n")),
        ("routed-arc", format!("M48\nMETRIC\n{tools}T01\nG00X0.0Y0.0\nM15\nG02X4.0Y0.0A2.5\nG03X8.0Y0.0I2.0J0.0\nM16\nG05\nM30\n")),
        ("rows", format!("M48\nMETRIC\n{tools}T01\nX1.0Y1.0\nR4X2.54\nT02\nX1.0Y5.0\nR02Y1.0\nM30\n")),
        ("incremental", format!("M48\nMETRIC\n{tools}G91\nT01\nX1.0Y1.0\nX1.0\nY2.0\nG90\nX9.0Y9.0\nM30\n")),
        ("pattern", format!("M48\nMETRIC\n{tools}T01\nM25\nX1.0Y1.0\nX2.0Y2.0\nM01\nM02X5.0\nM02X5.0\nM08\nT02\nX1.0Y9.0\nM30\n")),
    ]
}

/// Every file below the directory NIHILO_GERBERS, on a grid of 10 um or as fine as
/// 25 million pixels allow. Prints what differs; people have to look at that, as the
/// referees are wrong, too.
#[test]
#[ignore = "a campaign over files that are not part of this repository"]
fn files_of_a_directory() {
    let root = std::env::var("NIHILO_GERBERS").expect("NIHILO_GERBERS names a directory");
    let mut paths = vec![std::path::PathBuf::from(root)];
    let (mut jobs, mut read, mut failed) = (Vec::new(), 0, 0);
    let dir = scratch("campaign");
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            let mut below: Vec<_> = std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()).collect();
            below.sort();
            paths.extend(below.into_iter().rev());
            continue;
        }
        let name = path.to_string_lossy().into_owned();
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        let head: String = text.chars().take(3000).collect();
        let start = std::time::Instant::now();
        let (kind, area, problems) = if head.contains("%FS") || head.contains("%MO") || head.contains("%ADD") {
            let image = gerber::read(&text);
            ("gerber", image.area(), image.problems)
        } else if head.contains("M48") || head.lines().any(|l| l.trim() == "M72" || l.starts_with("T01")) {
            let drill = excellon::read(&text);
            ("drill", drilled(&drill.holes), drill.problems)
        } else {
            continue;
        };
        let took = start.elapsed().as_millis();
        read += 1;
        failed += usize::from(problems.iter().any(|p| p.fatal));
        println!("{name}: {kind}, {took} ms{}", problems.iter().map(|p| format!("\n    line {}: {}", p.line, p.what)).collect::<String>());
        let Some(b) = bounds(&area) else { continue };
        let b = b.grown(1.0);
        let window = [b.min.0, b.min.1, b.max.0, b.max.1];
        // Drawings may be metres large. gerbv wants whole dots per inch.
        let step = ((b.max.0 - b.min.0) * (b.max.1 - b.min.1) / 3e7).sqrt().max(0.02);
        let step = 25.4 / (25.4 / step + 1e-6).floor();
        let picture = dir.join(name.replace(['/', ' '], "_"));
        jobs.push(
            json!({"name": name, "path": path, "kind": kind, "step": step, "window": window, "rings": rings(&area), "picture": picture}),
        );
    }
    println!("{read} files read, {failed} of them with fatal problems");
    let file = dir.join("jobs.json");
    std::fs::write(&file, Value::Array(jobs).to_string()).unwrap();
    println!("now: raster.py {}", file.display());
}

/// Compares `area` with both referees on a grid of 10 um; returns what is wrong.
fn compare(name: &str, jobs: Vec<Value>, exceptions: &[(&str, &str, &str)]) {
    let dir = scratch(name);
    let file = dir.join("jobs.json");
    std::fs::write(&file, Value::Array(jobs).to_string()).unwrap();
    let Some(out) = python("raster.py", &[&file]) else {
        println!("gerbonara is not installed: nothing compared");
        return;
    };
    let mut wrong = Vec::new();
    for r in serde_json::from_str::<Value>(&out).unwrap().as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        assert!(r["covered_mm2"].as_f64().unwrap() > 0.1, "{name} is empty");
        for referee in ["gerbonara", "gerbv"] {
            if r[referee].is_null() {
                println!("{referee} is not installed: {name} is not compared with it");
                continue;
            }
            let excused = exceptions.iter().any(|(n, who, _)| (*n, *who) == (name, referee));
            if (r[referee][1] == 0) == excused {
                wrong.push(format!("{name}: {referee} {}", r[referee]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn job(dir: &str, name: &str, kind: &str, text: &str, area: &[Polygon]) -> Value {
    let dir = scratch(&format!("{dir}-{name}"));
    let path = dir.join(if kind == "drill" { "a.drl" } else { "a.gbr" });
    std::fs::write(&path, text).unwrap();
    let b = bounds(area).unwrap_or_else(|| panic!("{name} is empty")).grown(1.0);
    let window = [b.min.0, b.min.1, b.max.0, b.max.1];
    json!({"name": name, "path": path, "kind": kind, "step": 0.01, "window": window, "rings": rings(area), "picture": dir.join("differs")})
}

#[test]
fn gerber_features() {
    let mut jobs = Vec::new();
    for (name, text) in gerbers() {
        let image = gerber::read(&text);
        assert!(image.problems.is_empty(), "{name}: {:?}", image.problems);
        jobs.push(job("gerber", name, "gerber", &text, &image.area()));
    }
    compare("gerber-features", jobs, REFEREE_WRONG);
}

/// No referee knows aperture blocks and transformations: here the same picture is
/// drawn without them.
#[test]
fn blocks_and_transformations() {
    let by_hand = [
        (
            "block",
            "%ADD10C,1*%\n%ADD11C,0.5*%\n%ADD13C,0.25*%\n\
            D10*\nX0Y0D03*\nX2000000Y0D03*\nX0Y0D02*\nX2000000Y1000000D01*\n\
            X5000000Y0D03*\nX7000000Y0D03*\nX5000000Y0D02*\nX7000000Y1000000D01*\n\
            X0Y5000000D03*\nX0Y7000000D03*\nX0Y5000000D02*\nX-1000000Y7000000D01*\n\
            X8000000Y5000000D03*\nX6000000Y5000000D03*\nX8000000Y5000000D02*\nX6000000Y6000000D01*\n\
            D11*\nX12000000Y0D03*\nX13000000Y0D03*\nX12000000Y0D02*\nX13000000Y500000D01*\n\
            %LPC*%\nX0Y0D03*\nX5000000Y0D03*\nX0Y5000000D03*\nX8000000Y5000000D03*\nD13*\nX12000000Y0D03*\n",
        ),
        (
            "transformed",
            "%AMFLAG*4,1,4,0,0,2,0,2,0.5,1,1,0,0,$1*%\n%AMTURNED*4,1,4,0,0,-2,0,-2,0.5,-1,1,0,0,30*%\n\
            %AMDOWN*4,1,4,0,0,2,0,2,-0.5,1,-1,0,0,0*%\n%AMBIG*4,1,4,0,0,3,0,3,0.75,1.5,1.5,0,0,30*%\n\
            %AMSLOT*21,1,1.5,1.5,0,0,30*1,1,1.5,0.75,0,30*1,1,1.5,-0.75,0,30*%\n\
            %AMLEFT*4,1,4,0,0,-2,0,-2,0.5,-1,1,0,0,0*%\n\
            %ADD10FLAG,0*%\nD10*\nX0Y0D03*\n%ADD11LEFT*%\nD11*\nX5000000Y0D03*\n%ADD12DOWN*%\nD12*\nX10000000Y0D03*\n\
            %ADD13FLAG,180*%\nD13*\nX15000000Y0D03*\n%ADD14FLAG,30*%\nD14*\nX0Y5000000D03*\n%ADD15TURNED*%\nD15*\n\
            X5000000Y5000000D03*\n%ADD16BIG*%\nD16*\nX10000000Y5000000D03*\n%ADD17SLOT*%\nD17*\nX15000000Y5000000D03*\n",
        ),
    ];
    for (name, body) in by_hand {
        let (_, text) = gerbers().into_iter().find(|(n, _)| *n == name).unwrap();
        let (a, b) = (gerber::read(&text), gerber::read(&format!("{HEAD}{body}M02*\n")));
        assert!(b.problems.is_empty(), "{:?}", b.problems);
        let (a, b) = (a.area(), b.area());
        let differs = area(&subtract(&a, &b)) + area(&subtract(&b, &a));
        assert!(area(&a) > 5.0 && differs < 0.05, "{name}: {differs} mm2 of {}", area(&a));
    }
}

/// Where the end of a line got lost, no hole and no track may get lost with it.
#[test]
fn two_places_in_one_line() {
    let drill = excellon::read("M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y2.0X3.0Y2.0\nM30\n");
    assert!(drill.problems.iter().any(|p| p.fatal && p.line == 6), "{:?}", drill.problems);
    let image = gerber::read(&format!("{HEAD}%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000000Y0D01X2000000Y0D01*\nM02*\n"));
    assert!(image.problems.iter().any(|p| p.fatal), "{:?}", image.problems);
}

#[test]
fn drill_features() {
    let mut jobs = Vec::new();
    for (name, text) in drills() {
        let drill = excellon::read(&text);
        assert!(drill.problems.is_empty(), "{name}: {:?}", drill.problems);
        jobs.push(job("drill", name, "drill", &text, &drilled(&drill.holes)));
    }
    compare("drill-features", jobs, REFEREE_WRONG);
}
