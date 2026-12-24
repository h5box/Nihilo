//! How fast translated firmware runs, and how soon a changed image is ready. The
//! limits are far from what a quiet machine reaches; `--nocapture` shows the
//! numbers.

mod cpu;

use cpu::{INTERPRETED, directory, firmware_for, mcu, simulator};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::{Firmware, HEADERS, aot};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

/// Measurements do not get into each other's way.
static ALONE: Mutex<()> = Mutex::new(());

fn small(isa: &str, define: &str) -> Firmware {
    firmware_for(&mcu(isa), &["-O2", define], &[("speed.c", include_str!("cpu/speed.c"))])
}

/// Millions of instructions and seconds of the chip for a second of the host.
fn speed(exe: &Path) -> (f64, f64) {
    let out = Command::new(exe).args(["--quiet", "--end", "9000000"]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("code 42 "), "{said}");
    let words: Vec<&str> = said.split_whitespace().collect();
    let number = |name: &str| words[words.iter().position(|w| *w == name).unwrap() + 1].parse::<f64>().unwrap();
    (number("retired") / number("host") / 1e6, number("time") / number("host") / 1e12)
}

#[test]
fn millions_of_instructions() {
    let _alone = ALONE.lock();
    let isa = "rv32ec";
    // 40 million instructions; a quarter of a second of polling, and as much of pauses.
    let programs = [
        ("computing", "-DCOMPUTE=250", 100.0),
        ("polling a register of which the chip says nothing", "-DWAIT=250000000", 20.0),
        ("pausing by a counter that it has explained", "-DPAUSES=100000", 100.0),
    ];
    for (what, define, least) in programs {
        let f = small(isa, define);
        let (fast, real) = speed(&simulator(isa, &f, &[]));
        let (slow, _) = speed(&simulator(isa, &f, &[INTERPRETED]));
        println!("{what}: {fast:.0} million instructions/s, {real:.0} times real time; interpreted {slow:.0} million/s");
        assert!(fast > least, "{what}: {fast} million instructions/s");
        assert!(fast > 2.0 * slow, "{what}: {fast} against {slow} interpreted");
    }
}

/// Seconds of processors that children of this process have used, on Linux.
fn children() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    // Fields 16 and 17 of all, in hundredths.
    Some((after[13].parse::<f64>().ok()? + after[14].parse::<f64>().ok()?) / 100.0)
}

/// Translates and compiles what the cache lacks: seconds until then, seconds of
/// processors, objects made.
fn rebuild(cache: &Path, f: &Firmware, isa: &str) -> (f64, f64, usize) {
    let objects = || {
        let all = std::fs::read_dir(cache).into_iter().flatten();
        all.filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|e| e == "o")).count()
    };
    let (before, begun, used) = (objects(), Instant::now(), children().unwrap_or(0.0));
    let cc = Cc::new(cache).unwrap();
    let include = format!("-I{}", cc.directory([HEADERS, aot::FILES].concat()).unwrap().display());
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain([include]).collect();
    let files = aot::translate(f, &mcu(isa), "test_chip").unwrap();
    let dir = cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
    let units: Vec<(PathBuf, Vec<String>)> = files.iter().map(|(n, _)| (dir.join(n), flags.clone())).collect();
    cc.objects(&units, Key::Text).unwrap();
    (begun.elapsed().as_secs_f64(), children().unwrap_or(0.0) - used, objects() - before)
}

/// Four times the same programs, 16 KiB, with one constant to change.
fn large(isa: &str, constant: u32) -> Firmware {
    let mut parts = Vec::new();
    for n in 1..=4 {
        let text = format!("#define main main{n}\n#define crc32 crc32_{n}\n{}\n", include_str!("cpu/programs.c"));
        parts.push((format!("part{n}.c"), text));
    }
    parts[1].1 += &format!("uint32_t odd(uint32_t v) {{ return v * 3 ^ {constant}; }}\n");
    let main = "#include \"firmware.h\"\nint main1(void), main2(void), main3(void), main4(void);\nuint32_t odd(uint32_t);\n\
                int main(void) { return main1() + main2() + main3() + main4() + (int)odd(1); }\n";
    parts.push(("main.c".into(), main.into()));
    let sources: Vec<(&str, &str)> = parts.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    firmware_for(&mcu(isa), &["-O2"], &sources)
}

/// 16 KiB, the whole flash of the smallest chips, are to be ready in less than
/// two seconds on four processors: eight seconds of one, at most.
#[test]
fn a_changed_image_is_soon_ready() {
    let _alone = ALONE.lock();
    let (isa, cache) = ("rv32ec", directory("speed-rebuild"));
    let f = large(isa, 0x700);
    assert!((15_000..18_000).contains(&f.image.len()), "{} bytes", f.image.len());
    let (time, processor, all) = rebuild(&cache, &f, isa);
    println!("{} bytes, everything: {time:.2} s, {processor:.2} s of processors for {all} files", f.image.len());
    assert!(processor < 8.0, "{processor} s of processors");
    // An instruction with another number in it: its file, and the image.
    let (time, processor, few) = rebuild(&cache, &large(isa, 0x701), isa);
    println!("one constant: {time:.2} s, {processor:.2} s of processors for {few} files");
    assert_eq!(few, 2);
    let (time, processor, none) = rebuild(&cache, &f, isa);
    println!("nothing: {time:.2} s, {processor:.2} s of processors for {none} files");
    assert_eq!(none, 0);
}
