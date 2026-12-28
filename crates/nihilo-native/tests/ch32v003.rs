//! The CH32V003: the model against its reference manual, and the firmware side of
//! `hal.h` against the model. The tests are C programs in ch32v003/; rig.h there says
//! how they work, and calls.h how they get firmware to call the functions of the HAL.

use nihilo_ir::{BehaviorKind, McuInfo};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::{Firmware, HEADERS, aot, names};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What the tests share.
struct Lab {
    cc: Cc,
    /// All sources, under the names used here.
    dir: PathBuf,
    host_flags: Vec<String>,
    /// The chip and its surroundings, for every test program.
    objects: Vec<PathBuf>,
    chip: McuInfo,
}

static LAB: LazyLock<Lab> = LazyLock::new(Lab::new);

/// Files under `dir` with their paths behind `prefix`, in order.
fn files(dir: &Path, prefix: &str, list: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            files(&path, &format!("{name}/"), list);
        } else {
            list.push((name, std::fs::read(&path).unwrap()));
        }
    }
}

impl Lab {
    fn new() -> Lab {
        // Any design with the chip knows the names of its pins and what package.nhl says.
        let sample = nihilo_lang::Project::load(&Path::new(ROOT).join("examples/sentinel")).unwrap();
        let design = nihilo_lang::compile(&sample).design.expect("the sample compiles");
        let part = design.part_by_path("mcu").unwrap();
        let Some(BehaviorKind::Mcu(chip)) = design.def(part).behavior.as_ref().map(|b| &b.kind) else { panic!("it is a microcontroller") };

        let mut list: Vec<(String, Vec<u8>)> = HEADERS.iter().map(|(n, text)| (n.to_string(), text.as_bytes().to_vec())).collect();
        list.push(("names.h".into(), names::model_header(&design, part).into_bytes()));
        let sources = [
            ("registry/mcu/ch32v003", "chip/"),
            ("crates/nihilo-native/fw", "fw/"),
            ("crates/nihilo-native/tests/bench", "bench/"),
            ("crates/nihilo-native/tests/ch32v003", "tests/"),
        ];
        sources.iter().for_each(|(from, prefix)| files(&Path::new(ROOT).join(from), prefix, &mut list));

        let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("ch32v003")).unwrap();
        let dir = cc.directory(list).unwrap();
        let mut host_flags: Vec<String> = HOST_FLAGS.iter().map(|s| s.to_string()).collect();
        host_flags.extend(["-Werror".into(), "-include".into(), dir.join("names.h").display().to_string()]);
        host_flags.extend(["", "bench", "tests"].map(|sub| format!("-I{}", dir.join(sub).display())));
        let mut lab = Lab { cc, dir, host_flags, objects: Vec::new(), chip: *chip.clone() };
        lab.objects = lab.compile(&["chip/soc.c", "tests/rig.c", "bench/bus.c", "tests/calls.c"], &lab.host_flags);
        lab
    }

    fn compile(&self, files: &[&str], flags: &[String]) -> Vec<PathBuf> {
        let units: Vec<_> = files.iter().map(|f| (self.dir.join(f), flags.to_vec())).collect();
        self.cc.objects(&units, Key::Text).unwrap().into_iter().map(|b| b.path).collect()
    }

    /// `program` with these files of the package, for a board with this board.h: small and freestanding as Nihilo builds firmware,
    /// with every warning an error, and with the flags that package.nhl adds.
    fn firmware(&self, startup: &[String], program: &str, defines: &[&str], board: &str) -> PathBuf {
        let target = ["--target=riscv32-unknown-none-elf", &format!("-march={}_zicsr", self.chip.isa), "-mabi=ilp32e"].map(String::from);
        let fixed = "-Os -ffreestanding -fno-builtin -nostdlib -ffunction-sections -fdata-sections -Wall -Wextra -Werror";
        let mut flags = target.to_vec();
        flags.extend(fixed.split_whitespace().map(String::from));
        flags.extend(self.chip.cflags.iter().cloned());
        flags.extend(defines.iter().map(|d| format!("-D{d}")));
        let header = self.cc.directory([("board.h", board)]).unwrap();
        let includes = [self.dir.join("fw"), self.dir.join("chip").join(&self.chip.include), header];
        flags.extend(includes.iter().map(|d| format!("-I{}", d.display())));

        let startup: Vec<String> = startup.iter().map(|f| format!("chip/{f}")).collect();
        let mut files: Vec<&str> = startup.iter().map(String::as_str).collect();
        files.extend([program, "fw/builtins.c", "fw/softfloat.c"]);
        let script = self.dir.join("chip").join(&self.chip.linker_script);
        let mut link = target.to_vec();
        link.extend(["-nostdlib", "-fuse-ld=lld", "-Wl,--gc-sections"].map(String::from));
        link.push(format!("-T{}", script.display()));
        self.cc.link(&self.compile(&files, &flags), &link, "elf").unwrap()
    }

    /// polls.c with the chip and this firmware, which gets to the chip only through polls.c.
    fn polls(&self, elf: &Path, defines: &[&str]) -> PathBuf {
        let firmware = Firmware::read(elf, &self.chip).unwrap_or_else(|e| panic!("{e:#?}"));
        let code = aot::translate(&firmware, &self.chip, "watched").unwrap_or_else(|e| panic!("{e:#?}"));
        let dir = self.cc.directory(code.iter().map(|(name, text)| (name, text))).unwrap();
        let headers = self.cc.directory([HEADERS, aot::FILES].concat()).unwrap();
        let mut flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
        flags.extend(["-Werror".into(), format!("-I{}", headers.display())]);
        let with = |flags: &[String]| [flags, &defines.iter().map(|d| format!("-D{d}")).collect::<Vec<_>>()].concat();
        let units: Vec<_> = code.iter().map(|(name, _)| (dir.join(name), with(&flags))).collect();
        let mut objects = self.compile(&["chip/soc.c"], &self.host_flags);
        objects.extend(self.compile(&["tests/polls.c"], &with(&self.host_flags)));
        objects.extend(self.cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}")).into_iter().map(|b| b.path));
        self.cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap()
    }

    /// Builds the test program `name` and runs it. It says `ok` or what is wrong.
    fn run(&self, name: &str, arguments: &[PathBuf]) {
        let own = self.compile(&[&format!("tests/{name}.c")], &self.host_flags);
        let exe = self.cc.link(&[&self.objects[..], &own].concat(), &["-lm"], "exe").unwrap();
        let out = Command::new(exe).args(arguments).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "ok");
        assert!(out.status.success(), "{:?}", out.status);
    }
}

macro_rules! model {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            LAB.run(stringify!($name), &[]);
        })*
    };
}
model!(registers core clock pins power watchdog timer counting usart i2c adc dma);

/// Tests of the HAL on boards that differ in their board.h. The program gets the firmware
/// for each, and package.nhl.
macro_rules! hal {
    ($($name:ident [$($board:expr),*])*) => {
        $(#[test]
        fn $name() {
            let mut arguments = vec![$(LAB.firmware(&LAB.chip.startup, "tests/puppet.c", &[], $board)),*];
            arguments.push(LAB.dir.join("chip/package.nhl"));
            LAB.run(stringify!($name), &arguments);
        })*
    };
}
const PLAIN: &str = "";
hal! {
    hal_time [PLAIN]
    hal_pins [PLAIN]
    hal_i2c [PLAIN]
    hal_uart [PLAIN, "#define BOARD_REMAP_USART1 2\n", "#define BOARD_REMAP_USART1 3\n"]
    hal_pwm [
        PLAIN,
        "#define BOARD_REMAP_TIM1 1\n#define BOARD_REMAP_TIM2 1\n",
        "#define BOARD_REMAP_TIM1 2\n#define BOARD_REMAP_TIM2 2\n",
        "#define BOARD_REMAP_TIM1 3\n#define BOARD_REMAP_TIM2 3\n"
    ]
    hal_pulses [
        PLAIN,
        "#define BOARD_REMAP_TIM1 1\n#define BOARD_REMAP_TIM2 1\n",
        "#define BOARD_REMAP_TIM1 2\n#define BOARD_REMAP_TIM2 2\n",
        "#define BOARD_REMAP_TIM1 3\n#define BOARD_REMAP_TIM2 3\n"
    ]
    hal_adc [PLAIN]
    hal_start [PLAIN]
}

/// RM 6.5.2 and QK 3.1 ask for a `fence.i` after interrupts have been masked, or one may still be
/// taken behind the mask. The model takes none there, so the image itself has to show it.
#[test]
fn masks_are_fenced() {
    let elf = LAB.firmware(&LAB.chip.startup, "tests/puppet.c", &[], PLAIN);
    let image = Firmware::read(&elf, &LAB.chip).unwrap_or_else(|e| panic!("{e:#?}")).image;
    let word = |at: usize| image.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    // csrrci rd, mstatus, 8 and what stands behind it
    let masks: Vec<usize> = (0..image.len()).step_by(2).filter(|&at| word(at).is_some_and(|w| w & !0xf80 == 0x3004_7073)).collect();
    assert!(!masks.is_empty());
    for at in masks {
        assert_eq!(word(at + 4), Some(0x0000_100f), "no fence.i behind the mask at {at:#x}");
    }
}

/// What polls.c has seen, by line. The bytes of the state come last.
fn seen(exe: &Path, arguments: &[&str]) -> Vec<String> {
    let out = Command::new(exe).args(arguments).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{arguments:?}: {}, last: {:?}", out.status, text.lines().last());
    text.lines().map(String::from).collect()
}

fn same(a: &[String], b: &[String], what: &str) {
    let n = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    assert!(a == b, "{what}: line {n} differs: {:?} instead of {:?}", a.get(n), b.get(n));
}

/// Runs waiting.c as usual, in pieces, and with a chip that is asked for each value and has
/// to answer as it has said before.
fn waits(program: u32, turns: u32, levels: impl Iterator<Item = u32>) {
    let without_hal = &LAB.chip.startup[..1];
    let elf = LAB.firmware(without_hal, "tests/waiting.c", &[&format!("SEED={program}"), &format!("TURNS={turns}")], PLAIN);
    let usual = LAB.polls(&elf, &[]);
    let asked = [&["NH_ASK=1"][..], &["NH_ASK=1", "NH_START(f,b)=NH_UNKNOWN"]].map(|defines| LAB.polls(&elf, defines));
    for level in levels.map(|l| l.to_string()) {
        let whole = seen(&usual, &[&level]);
        let state = whole.iter().position(|l| l == "state").expect("polls.c says it");
        same(&seen(&usual, &[&level, "cut"]), &whole, &format!("{program}-{level} in pieces"));
        for (exe, how) in asked.iter().zip(["translated", "interpreted"]) {
            same(&seen(exe, &[&level])[..state], &whole[..state], &format!("{program}-{level} {how}, each read asked for"));
        }
        println!("{program}-{level}: {}", whole.iter().find(|l| l.contains(" ps, ")).unwrap());
    }
}

#[test]
fn polls() {
    waits(1, 12, 0..3);
}

/// `SEEDS=100..200 cargo test --test ch32v003 polls_campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes a long time"]
fn polls_campaign() {
    let seeds = std::env::var("SEEDS").unwrap_or("0..20".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        waits(seed, 100, 0..16);
    }
}
