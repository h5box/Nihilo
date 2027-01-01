//! Every behavioural model of the registry alone on the bench of `bench/`,
//! against what the datasheet of its part says. The programs are in `models/`.

use nihilo_ir::{BehaviorKind, Design, PartId};
use nihilo_lang::Project;
use nihilo_native::HEADERS;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::names::model_header;
use nihilo_native::number::values;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BENCH: &[(&str, &str)] = &[
    ("bench.h", include_str!("bench/bench.h")),
    ("bench.c", include_str!("bench/bench.c")),
    ("listen.c", include_str!("models/listen.c")),
];

/// The same for a driver that moves the pins itself.
const PINS: &[(&str, &str)] = &[("pins.h", include_str!("models/pins.h")), ("pins.c", include_str!("models/pins.c"))];

/// What a driver needs to run on the bench as if on a microcontroller.
const HAL: &[(&str, &str)] = &[
    ("hal.h", include_str!("../fw/hal.h")),
    ("hal_mcu.h", include_str!("models/hal_mcu.h")),
    ("bus.h", include_str!("models/bus.h")),
    ("bus.c", include_str!("models/bus.c")),
];

/// Functions that models take from the runtime.
const MATH: &[(&str, &str)] = &[("nh_math.h", include_str!("../rt/nh_math.h")), ("nh_math.c", include_str!("../rt/nh_math.c"))];

/// What reads displays in a finished program.
const EYE: &[(&str, &str)] = &[("eye.h", include_str!("../rt/eye.h")), ("eye.c", include_str!("../rt/eye.c"))];

struct Rig {
    project: Project,
    design: Design,
    cc: Cc,
}

impl Rig {
    fn new() -> Rig {
        let mut project = Project::detached();
        project.overlay.insert(project.manifest.device.hardware.clone(), include_str!("models/parts.nhl").into());
        let compiled = nihilo_lang::compile(&project);
        let design = compiled.design.unwrap_or_else(|| panic!("the test device does not compile: {:?}", compiled.diags));
        let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("models")).unwrap();
        Rig { project, design, cc }
    }

    fn part(&self, path: &str) -> PartId {
        self.design.part_by_path(path).unwrap()
    }

    /// The model of a part, the names in front of it, and the bench.
    fn sources(&self, part: PartId) -> Vec<(String, String)> {
        let def = self.design.def(part);
        let behavior = def.behavior.as_ref().unwrap();
        assert_eq!(behavior.kind, BehaviorKind::Device);
        let package = self.project.registry.get(&def.package).unwrap();
        let mut files = [owned(HEADERS), owned(MATH), owned(BENCH)].concat();
        let (home, file) = self.project.registry.file(&package.path, &behavior.file).unwrap();
        for (from, name) in self.project.registry.with_includes(home, file) {
            let shown = if from.path == home.path { name.clone() } else { format!("{}/{name}", from.path) };
            files.push((shown, from.text(&name).unwrap().into()));
        }
        // What a shared header includes by a name that is not its own package's.
        files.extend(
            package
                .files
                .iter()
                .filter(|(name, _)| name.ends_with(".csv"))
                .map(|(name, _)| (name.clone(), package.text(name).unwrap().into())),
        );
        files.push(("names.h".into(), model_header(&self.design, part)));
        files
    }

    /// Files of the package of a part, by name, and what they need to run here.
    fn driver(&self, part: PartId, names: &[&str]) -> Vec<(String, String)> {
        let registry = &self.project.registry;
        let own = &self.design.def(part).package;
        // `sensor/ltr303/ltr303_drv.c` in the package of the LTR-329 is a file of the LTR-303.
        let from = self.design.def(part).drivers.iter().find_map(|d| registry.file(own, d)).map_or(own.as_str(), |(p, _)| &p.path);
        self.driver_in(from, names)
    }

    fn driver_in(&self, package: &str, names: &[&str]) -> Vec<(String, String)> {
        let package = self.project.registry.get(package).unwrap();
        let files = names.iter().map(|n| (n.to_string(), package.text(n).unwrap().into()));
        files.chain(owned(HAL)).collect()
    }

    /// Compiles C files as Nihilo does and links them.
    fn build(&self, files: &[(String, String)], flags: &[&str]) -> PathBuf {
        let dir = self.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
        let all = flags_for(&dir, HOST_FLAGS, flags);
        let units: Vec<_> = sources_in(files).map(|f| (dir.join(f), all.clone())).collect();
        let built = self.cc.objects(&units, Key::Path).unwrap();
        for b in &built {
            assert!(b.warnings.0.is_empty(), "{:?}", b.warnings);
        }
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        self.cc.link(&objects, &["-lm"], "exe").unwrap()
    }

    /// Runs a program that ends with 0 when every check in it holds. Returns it.
    fn check(&self, files: &[(String, String)]) -> PathBuf {
        let exe = self.build(files, &[]);
        succeed(&exe, &[]);
        if let Some(checked) = self.build_checked(files, &[]) {
            succeed(&checked, &[]);
        }
        exe
    }

    /// The same with the sanitizers of gcc; clang's need a runtime that not every
    /// machine has. `None` without gcc.
    fn build_checked(&self, files: &[(String, String)], flags: &[&str]) -> Option<PathBuf> {
        if Command::new("gcc").arg("--version").output().is_err() {
            println!("no gcc here: nothing was checked for undefined behaviour");
            return None;
        }
        let dir = self.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
        let sanitize = ["-std=c11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-fno-sanitize-recover=all"];
        let mut all = flags_for(&dir, &sanitize, flags);
        all.push("-fsanitize=address,undefined,float-cast-overflow,float-divide-by-zero".into());
        let name = nihilo_native::cc::hash([dir.as_os_str().as_encoded_bytes(), all.concat().as_bytes()]);
        let exe = dir.with_file_name(format!("{name}.checked"));
        let units = sources_in(files).map(|f| dir.join(f));
        let out = Command::new("gcc").args(&all).args(units).arg("-o").arg(&exe).arg("-lm").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(exe)
    }
}

fn sources_in(files: &[(String, String)]) -> impl Iterator<Item = &String> {
    files.iter().map(|(n, _)| n).filter(|n| n.ends_with(".c"))
}
fn flags_for(dir: &Path, general: &[&str], own: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = general.iter().chain(own).map(|s| s.to_string()).collect();
    all.extend([format!("-I{}", dir.display()), "-include".into(), format!("{}/names.h", dir.display())]);
    all
}

fn succeed(exe: &Path, args: &[&str]) -> Output {
    let out = Command::new(exe).args(args).output().unwrap();
    let said = [out.stdout.as_slice(), out.stderr.as_slice()].concat();
    assert!(out.status.success(), "{}: {}", out.status, String::from_utf8_lossy(&said));
    out
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
}

/// Runs a program that ends with 0 when every check in it holds.
fn check(part: &str, name: &str, program: &str) {
    check_with(part, name, program, |_, _| Vec::new());
}

/// The same with more files. Returns the program.
fn check_with(part: &str, name: &str, program: &str, more: impl Fn(&Rig, PartId) -> Vec<(String, String)>) -> PathBuf {
    let rig = Rig::new();
    let id = rig.part(part);
    let mut files = rig.sources(id);
    files.extend(more(&rig, id));
    files.push((format!("test_{name}"), program.into()));
    rig.check(&files)
}

#[test]
fn terminal() {
    check("term", "terminal.c", include_str!("models/terminal.c"));
    fuzz("term", 1, 10, 1000);
}

#[test]
fn button() {
    check("sw", "button.c", include_str!("models/button.c"));
    fuzz("sw", 1, 10, 1000);
}

#[test]
fn amplifiers() {
    let tone = |_: &Rig, _| vec![("tone.h".into(), include_str!("models/tone.h").into())];
    check_with("loud", "pam8302a.c", include_str!("models/pam8302a.c"), tone);
    check_with("old", "lm386.c", include_str!("models/lm386.c"), tone);
    check_with("clear", "max98357a.c", include_str!("models/max98357a.c"), tone);
    fuzz("clear", 1, 3, 200);
    fuzz("loud", 1, 3, 200);
    fuzz("old", 1, 3, 200);
}

#[test]
fn ekmc1601() {
    check("walker", "ekmc1601.c", include_str!("models/ekmc1601.c"));
    fuzz("walker", 1, 3, 200);
}

#[test]
fn converter_of_sound() {
    let tone = |_: &Rig, _| vec![("tone.h".into(), include_str!("models/tone.h").into())];
    check_with("line", "pcm5100a.c", include_str!("models/pcm5100a.c"), tone);
    fuzz("line", 1, 3, 200);
}

#[test]
fn microphone() {
    let tone = |_: &Rig, _| vec![("tone.h".into(), include_str!("models/tone.h").into())];
    check_with("microphone", "ics43434.c", include_str!("models/ics43434.c"), tone);
    fuzz("microphone", 1, 3, 200);
}

#[test]
fn speaker() {
    let tone = |_: &Rig, _| vec![("tone.h".into(), include_str!("models/tone.h").into())];
    check_with("ear", "speaker.c", include_str!("models/speaker.c"), tone);
    fuzz("ear", 1, 3, 200);
}

#[test]
fn relays() {
    check("strong", "relay.c", include_str!("models/relay.c"));
    check("small", "relay.c", &["#define CHANGES_OVER\n", include_str!("models/relay.c")].concat());
    fuzz("strong", 1, 10, 1000);
    fuzz("small", 1, 10, 1000);
}

#[test]
fn slide_switch() {
    check("slide", "slide.c", include_str!("models/slide.c"));
    fuzz("slide", 1, 10, 1000);
}

#[test]
fn slide_switch_that_shorts() {
    check("big", "slide.c", include_str!("models/slide_shorting.c"));
    fuzz("big", 1, 10, 1000);
}

#[test]
fn ttp223() {
    check("key", "ttp223.c", include_str!("models/ttp223.c"));
    fuzz("key", 1, 10, 1000);
}

#[test]
fn encoder() {
    let driver = ["encoder_drv.c", "encoder_drv.h"];
    let hal = |rig: &Rig, part| rig.driver(part, &driver).into_iter().filter(|(n, _)| !n.starts_with("bus.")).collect();
    check_with("knob", "encoder.c", include_str!("models/encoder.c"), hal);
    fuzz("knob", 1, 10, 1000);
}

#[test]
fn buffer() {
    check("shift", "buffer.c", include_str!("models/buffer.c"));
    fuzz("shift", 1, 10, 1000);
}

#[test]
fn ws2812b() {
    check("light", "ws2812b.c", include_str!("models/ws2812b.c"));
    fuzz("light", 1, 10, 1000);
}

#[test]
fn usb_host() {
    check("host", "usb_host.c", include_str!("models/usb_host.c"));
    fuzz("host", 1, 10, 1000);
}

#[test]
fn sht40() {
    check("env", "sht40.c", include_str!("models/sht40.c"));
    fuzz("env", 1, 10, 1000);
}

#[test]
fn tmp117() {
    check("body", "tmp117.c", include_str!("models/tmp117.c"));
    fuzz("body", 1, 10, 1000);
}

#[test]
fn tmp117_driver() {
    let driver = ["tmp117_drv.c", "tmp117_drv.h"];
    check_with("body", "tmp117_drv.c", include_str!("models/tmp117_drv.c"), |rig, part| rig.driver(part, &driver));
}

/// One of the drivers that ask a sensor for one number.
fn check_reading(part: &str, driver: &str) {
    let program = format!("#define DRIVER_{}\n{}", driver.to_uppercase(), include_str!("models/read_drv.c"));
    let files = [format!("{driver}_drv.c"), format!("{driver}_drv.h")];
    let files = [files[0].as_str(), files[1].as_str()];
    check_with(part, "read_drv.c", &program, |rig, part| rig.driver(part, &files));
}

#[test]
fn tmp112() {
    let program = include_str!("models/tmp112.c");
    check("board", "tmp112.c", program);
    check("coarse", "tmp112.c", &format!("#define COARSE\n{program}"));
    fuzz("board", 1, 10, 1000);
}

#[test]
fn bme280() {
    check("weather", "bme280.c", include_str!("models/bme280.c"));
    fuzz("weather", 1, 10, 1000);
}

#[test]
fn bme280_driver() {
    let driver = ["bme280_drv.c", "bme280_drv.h"];
    check_with("weather", "bme280_drv.c", include_str!("models/bme280_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn bme688() {
    check("scent", "bme688.c", include_str!("models/bme688.c"));
    fuzz("scent", 1, 10, 1000);
}

#[test]
fn bme688_driver() {
    let driver = ["bme688_drv.c", "bme688_drv.h"];
    check_with("scent", "bme688_drv.c", include_str!("models/bme688_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn tsop38238() {
    let driver = ["ir_nec.c", "ir_nec.h"];
    let files = |rig: &Rig, part| {
        let mut files = rig.driver(part, &driver);
        files.retain(|(name, _)| !name.starts_with("bus."));
        files
    };
    check_with("remote", "tsop38238.c", include_str!("models/tsop38238.c"), files);
    fuzz("remote", 1, 10, 1000);
}

#[test]
fn tft() {
    let glasses = [("window_096", "TFT_096", "tft096", "2e-3"), ("window_114", "TFT_114", "tft114", "8e-3")];
    for (part, glass, model, amps) in glasses {
        let define = format!("#define GLASS {glass}\n#define GLASS_MODEL {model}\n#define GLASS_AMPS {amps}\n");
        let driver = |rig: &Rig, part| {
            let mut files = rig.driver(part, &["tft.c", "tft.h"]);
            files.retain(|(name, _)| !name.starts_with("bus."));
            files.extend(rig.driver_in("display/oled-096", &["font8x8.h"]).into_iter().take(1));
            [files, owned(PINS), owned(&[("hal_spi.h", include_str!("../fw/hal_spi.h"))])].concat()
        };
        check_with(part, "tft.c", &format!("{define}{}", include_str!("models/tft.c")), driver);
        fuzz(part, 1, 10, 1000);
    }
}

#[test]
fn bmp388() {
    check("summit", "bmp388.c", include_str!("models/bmp388.c"));
    fuzz("summit", 1, 10, 1000);
}

#[test]
fn bmp388_driver() {
    let driver = ["bmp388_drv.c", "bmp388_drv.h"];
    check_with("summit", "bmp388_drv.c", include_str!("models/bmp388_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn bmp581() {
    check("baro", "bmp581.c", include_str!("models/bmp581.c"));
    fuzz("baro", 1, 10, 1000);
}

/// The model and its driver.
#[test]
fn mmc5603() {
    let driver = ["mmc5603_drv.c", "mmc5603_drv.h", "field_sample.h"];
    check_with("compass", "mmc5603.c", include_str!("models/mmc5603.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn bmp581_driver() {
    let driver = ["bmp581_drv.c", "bmp581_drv.h"];
    check_with("baro", "bmp581_drv.c", include_str!("models/bmp581_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn light_sensors() {
    let program = include_str!("models/light.c");
    check("sun", "light.c", &format!("#define VISHAY\n{program}"));
    check("sky", "light.c", program);
    check("small_sky", "light.c", program);
    fuzz("sun", 1, 10, 1000);
    fuzz("small_sky", 1, 10, 1000);
    fuzz("sky", 1, 10, 1000);
}

#[test]
fn atgm336h() {
    let driver = ["nmea.c", "nmea.h"];
    check_with("ship", "atgm336h.c", include_str!("models/atgm336h.c"), |rig, part| rig.driver(part, &driver));
    fuzz("ship", 1, 10, 60);
}

#[test]
fn ds18b20() {
    // The test brings a wire of its own instead of the I2C bus.
    let driver = |rig: &Rig, part| {
        let mut files = rig.driver(part, &["ds18b20_drv.c", "ds18b20_drv.h"]);
        files.retain(|(name, _)| !name.starts_with("bus."));
        files
    };
    check_with("boiler", "ds18b20.c", include_str!("models/ds18b20.c"), driver);
    fuzz("boiler", 1, 10, 1000);
}

/// The driver of a part on SPI, which moves the pins itself.
fn by_hand(rig: &Rig, part: PartId, names: &[&str]) -> Vec<(String, String)> {
    let mut files = rig.driver(part, names);
    files.retain(|(name, _)| !name.starts_with("bus."));
    let shared = rig.project.registry.get("model/spi").unwrap();
    files.extend(["spi_hand.c", "spi_hand.h"].map(|n| (n.to_string(), shared.text(n).unwrap().into())));
    [files, owned(PINS)].concat()
}

#[test]
fn mlx90614() {
    let driver = ["mlx90614_drv.c", "mlx90614_drv.h"];
    check_with("skin", "mlx90614.c", include_str!("models/mlx90614.c"), |rig, part| rig.driver(part, &driver));
    fuzz("skin", 1, 10, 1000);
}

#[test]
fn max31855() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["max31855_drv.c", "max31855_drv.h"]);
    check_with("kiln", "max31855.c", include_str!("models/max31855.c"), driver);
    fuzz("kiln", 1, 10, 1000);
}

#[test]
fn max31865() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["max31865_drv.c", "max31865_drv.h"]);
    check_with("oven", "max31865.c", include_str!("models/max31865.c"), driver);
    fuzz("oven", 1, 10, 1000);
}

#[test]
fn ra_01sh() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["sx126x_drv.c", "sx126x_drv.h"]);
    check_with("lora", "ra_01sh.c", include_str!("models/ra_01sh.c"), driver);
    fuzz("lora", 1, 10, 1000);
}

#[test]
fn ra_02() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["sx1278_drv.c", "sx1278_drv.h"]);
    check_with("lora_433", "ra_02.c", include_str!("models/ra_02.c"), driver);
    fuzz("lora_433", 1, 10, 1000);
}

#[test]
fn w5500() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["w5500_drv.c", "w5500_drv.h"]);
    check_with("ether", "w5500.c", include_str!("models/w5500.c"), driver);
    fuzz("ether", 1, 10, 1000);
}

#[test]
fn wired_network() {
    check("lan", "lan.c", include_str!("models/lan.c"));
    check("caller", "lan_client.c", include_str!("models/lan_client.c"));
    fuzz("lan", 1, 10, 1000);
    fuzz("caller", 1, 10, 1000);
}

#[test]
fn lora_node() {
    check("far", "lora_node.c", include_str!("models/lora_node.c"));
    fuzz("far", 1, 10, 1000);
}

#[test]
fn tsc2046() {
    let driver = |rig: &Rig, part| by_hand(rig, part, &["tsc2046_drv.c", "tsc2046_drv.h"]);
    check_with("screen", "tsc2046.c", include_str!("models/tsc2046.c"), driver);
    fuzz("screen", 1, 10, 1000);
}

#[test]
fn bh1750() {
    check("window", "bh1750.c", include_str!("models/bh1750.c"));
    check_reading("window", "bh1750");
    fuzz("window", 1, 10, 1000);
}

#[test]
fn reading_drivers() {
    check_reading("board", "tmp112");
    check_reading("sun", "veml7700");
    check_reading("sky", "ltr303");
    check_reading("small_sky", "ltr303");
}

/// A sensor of Sensirion, its driver, and what no master would send.
fn check_sensirion(part: &str, sensor: &str) {
    let header = ("sensirion.h", include_str!("models/sensirion.h"));
    let define = format!("#define {}\n", sensor.to_uppercase());
    let model = format!("{define}{}", include_str!("models/sensirion.c"));
    check_with(part, "sensirion.c", &model, |_, _| owned(&[header]));
    let driver = format!("{define}{}", include_str!("models/sensirion_drv.c"));
    let files = [format!("{sensor}_drv.c"), format!("{sensor}_drv.h")];
    check_with(part, "sensirion_drv.c", &driver, |rig, id| {
        let mut all = rig.driver(id, &[files[0].as_str(), files[1].as_str()]);
        all.extend(owned(&[header]));
        all
    });
    fuzz(part, 1, 10, 1000);
}

#[test]
fn sht30() {
    check_sensirion("hall", "sht30");
}

#[test]
fn shtc3() {
    check_sensirion("room", "shtc3");
}

#[test]
fn aht20() {
    let driver = ["aht20_drv.c", "aht20_drv.h"];
    check_with("cellar", "aht20.c", include_str!("models/aht20.c"), |rig, part| rig.driver(part, &driver));
    fuzz("cellar", 1, 10, 1000);
}

#[test]
fn sgp40() {
    check_sensirion("nose", "sgp40");
}

#[test]
fn scd40() {
    check_sensirion("breath", "scd40");
}

/// The shared table of registers with what the chips of the registry do not use together.
#[test]
fn regmap() {
    let rig = Rig::new();
    let header = rig.project.registry.get("model/regmap").unwrap().text("regmap.h").unwrap();
    for (variant, table) in [
        ("REGMAP_BYTES", include_str!("models/regmap_bytes.csv")),
        ("REGMAP_PAIRED", include_str!("models/regmap_bytes.csv")),
        ("REGMAP_WORDS", include_str!("models/regmap_words.csv")),
    ] {
        let program = format!("#define {variant}\n{}", include_str!("models/regmap.c"));
        let own = [("names.h", ""), ("model/regmap/regmap.h", header), ("registers.csv", table), ("test_regmap.c", &program)];
        rig.check(&[owned(HEADERS), owned(BENCH), owned(&own)].concat());
    }
}

#[test]
fn ap2112k() {
    check("reg", "ap2112k.c", include_str!("models/ap2112k.c"));
    fuzz("reg", 1, 10, 1000);
}

#[test]
fn gates() {
    check("low", "gate.c", &["#define HIGH_SIDE 0\n", include_str!("models/gate.c")].concat());
    check("high", "gate.c", &["#define HIGH_SIDE 1\n", include_str!("models/gate.c")].concat());
    fuzz("low", 1, 10, 1000);
    fuzz("high", 1, 10, 1000);
}

#[test]
fn ssd1306() {
    let rows = ("ssd1315_rows.h", include_str!("models/ssd1315_rows.h"));
    check_with("oled", "ssd1306.c", include_str!("models/ssd1306.c"), |_, _| owned(&[rows]));
    fuzz("oled", 1, 10, 1000);
}

#[test]
fn sht40_driver() {
    let driver = ["sht40_drv.c", "sht40_drv.h"];
    check_with("env", "sht40_drv.c", include_str!("models/sht40_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn ws2812b_driver() {
    let driver = ["ws2812b.c", "ws2812b.h"];
    check_with("light", "ws2812b_drv.c", include_str!("models/ws2812b_drv.c"), |rig, part| rig.driver(part, &driver));
}

#[test]
fn button_driver() {
    let driver = ["button.c", "button.h"];
    check_with("sw", "button_drv.c", include_str!("models/button_drv.c"), |rig, part| rig.driver(part, &driver));
}

/// The sounder is a coil in the circuit, without a model of its own.
#[test]
fn buzzer_driver() {
    let rig = Rig::new();
    let driver = rig.driver_in("sounder/mlt8530", &["buzzer.c", "buzzer.h"]);
    let program = [("names.h", ""), ("test_buzzer_drv.c", include_str!("models/buzzer_drv.c"))];
    rig.check(&[owned(HEADERS), owned(BENCH), driver, owned(&program)].concat());
}

/// Besides the checks two pictures, as a person sees them: two rows of pixels in one
/// line of text. Look at a new one before it replaces the old.
#[test]
fn oled_driver() {
    let driver = ["oled.c", "oled.h", "font8x8.h"];
    let files = |rig: &Rig, part| [rig.driver(part, &driver), owned(EYE)].concat();
    let exe = check_with("oled", "oled.c", include_str!("models/oled.c"), files);
    let known = [("characters", include_str!("models/characters.txt")), ("sizes", include_str!("models/sizes.txt"))];
    for (name, picture) in known {
        let shown = String::from_utf8(succeed(&exe, &[name]).stdout).unwrap();
        assert!(shown == picture, "models/{name}.txt no longer shows what the display does:\n{shown}");
    }
}

/// A part for `fuzz.c`, with what means something to it: times in seconds, voltages at
/// its pins, bytes sent to it.
struct Fuzzed {
    part: &'static str,
    times: &'static [f64],
    volts: &'static [f64],
    words: &'static [u8],
}

const FUZZED: &[Fuzzed] = &[
    Fuzzed { part: "term", times: &[8.68e-6, 86.8e-6], volts: &[3.3], words: b"\r\n~" },
    Fuzzed { part: "cellar", times: &[1e-3, 5e-3, 75e-3], volts: &[3.3], words: &[0xac, 0x33, 0x00] },
    Fuzzed { part: "sw", times: &[1e-3, 10e-3], volts: &[3.3], words: &[0] },
    Fuzzed { part: "strong", times: &[250e-6, 5e-3, 10e-3, 15e-3], volts: &[0.0, 0.5, 2.0, 18.5, 24.0], words: &[0] },
    Fuzzed { part: "small", times: &[250e-6, 5e-3, 10e-3], volts: &[0.0, 0.4, 3.8, 5.0], words: &[0] },
    Fuzzed { part: "board", times: &[10.25e-3, 0.125, 0.25], volts: &[3.3], words: &[0, 1, 2, 3, 0x60, 0x61, 0xe1, 0xa0, 0xb0, 0x06] },
    Fuzzed { part: "sun", times: &[2.5e-3, 25e-3, 0.1, 0.6], volts: &[3.3], words: &[0, 1, 2, 3, 4, 6, 0x08, 0x10, 0xc0, 0x02] },
    Fuzzed { part: "small_sky", times: &[10e-3, 0.1, 0.5, 1.0], volts: &[3.3], words: &[0x80, 0x85, 0x88, 0x8b, 0x8c, 1, 0x1d, 2, 0x0a] },
    Fuzzed {
        part: "sky",
        times: &[10e-3, 50e-3, 0.1, 0.5],
        volts: &[3.3],
        words: &[0x80, 0x85, 0x88, 0x8b, 0x8c, 0x8f, 0x97, 0x9e, 1, 0x1d, 2, 0x0a],
    },
    Fuzzed {
        part: "weather",
        times: &[0.5e-3, 2e-3, 8e-3, 98e-3],
        volts: &[3.3],
        words: &[0x88, 0xd0, 0xe0, 0xb6, 0xf2, 0xf3, 0xf4, 0xf5, 0xf7, 0x27, 0x25, 5],
    },
    Fuzzed { part: "ear", times: &[40e-6, 0.5e-3], volts: &[0.0, 3.3], words: &[] },
    Fuzzed { part: "old", times: &[20e-6, 0.5e-3], volts: &[0.0, 0.4, 3.3, 5.0], words: &[] },
    Fuzzed { part: "loud", times: &[16e-6, 0.5e-3, 10e-3], volts: &[0.0, 1.2, 3.3, 5.0], words: &[] },
    Fuzzed {
        part: "scent",
        times: &[2e-3, 9e-3, 25e-3, 115e-3],
        volts: &[3.3],
        words: &[0x1d, 0x2c, 0x5a, 0x64, 0x59, 0x70, 0x71, 0x20, 0x72, 0x74, 0x25, 0x75, 0xe0, 0xb6],
    },
    Fuzzed { part: "walker", times: &[0.1, 0.5, 30.0], volts: &[0.0, 3.3], words: &[] },
    Fuzzed { part: "clear", times: &[20.8e-6, 100e-6, 1e-3], volts: &[0.0, 0.45, 1.06, 3.3, 5.0], words: &[] },
    Fuzzed { part: "line", times: &[20.8e-6, 100e-6, 1.0], volts: &[0.0, 3.3], words: &[] },
    Fuzzed { part: "microphone", times: &[20.8e-6, 100e-6], volts: &[0.0, 3.3], words: &[] },
    Fuzzed { part: "remote", times: &[5e-4, 9e-3, 108e-3], volts: &[3.3, 5.0], words: &[] },
    Fuzzed {
        part: "summit",
        times: &[2e-3, 2.5e-3, 5e-3, 19e-3, 80e-3],
        volts: &[3.3],
        words: &[0x03, 0x04, 0x11, 0x19, 0x46, 0x1b, 0x13, 0x33, 0x1c, 0x1d, 0x1f, 0x31, 0x7e, 0xb6],
    },
    Fuzzed {
        part: "baro",
        times: &[0.105e-3, 2e-3, 2.5e-3, 4e-3, 15e-3],
        volts: &[3.3],
        words: &[1, 0x14, 0x15, 0x3b, 0x3c, 0x1d, 0x27, 0x30, 0x31, 0x36, 0x37, 0x40, 0x70, 0x71, 0x72, 0x73, 0x7e, 0xb6],
    },
    Fuzzed { part: "ship", times: &[1e-4, 50e-3, 1.0], volts: &[3.3], words: &[] },
    Fuzzed {
        part: "skin",
        times: &[5e-3, 34e-3, 0.1, 0.25],
        volts: &[3.0],
        words: &[6, 7, 0x22, 0x24, 0x2e, 0xf0, 0xff, 0x07, 0xc8, 0x48, 0xe8, 0],
    },
    Fuzzed { part: "kiln", times: &[1e-6, 1e-3, 0.1], volts: &[0.0, 0.6, 0.62, 3.3], words: &[] },
    Fuzzed {
        part: "ether",
        times: &[1e-6, 500e-6, 1e-3, 0.1, 1.8],
        volts: &[0.0, 3.3],
        words: &[0x00, 0x01, 0x02, 0x03, 0x04, 0x08, 0x0c, 0x0f, 0x10, 0x20, 0x24, 0x28, 0x2e, 0x40, 0x80],
    },
    Fuzzed { part: "lan", times: &[1e-3, 0.1024], volts: &[], words: &[] },
    Fuzzed { part: "caller", times: &[5e-3, 0.2, 1.0], volts: &[], words: &[] },
    Fuzzed { part: "far", times: &[1e-3, 40e-3, 1.0], volts: &[], words: &[] },
    Fuzzed { part: "lora", times: &[1e-6, 100e-6, 4e-3, 40e-3], volts: &[-0.5, 0.0, 1.8, 3.3], words: &[] },
    Fuzzed {
        part: "lora_433",
        times: &[1e-6, 100e-6, 11e-3, 40e-3],
        volts: &[-0.5, 0.0, 1.8, 3.3],
        words: &[0x81, 0x08, 0x88, 0x8b, 0x8d, 0x8e, 0x8f, 0x80, 0x9e, 0x74],
    },
    Fuzzed { part: "screen", times: &[1e-6, 100e-6, 1e-3], volts: &[-0.5, 0.0, 0.5, 1.0, 2.0, 3.3, 5.0], words: &[] },
    Fuzzed { part: "oven", times: &[1e-6, 100e-6, 1e-3, 21e-3], volts: &[-0.5, 0.0, 0.5, 1.0, 2.0, 3.3, 5.0], words: &[] },
    Fuzzed { part: "boiler", times: &[1e-6, 15e-6, 60e-6, 480e-6, 10e-3], volts: &[3.3], words: &[] },
    Fuzzed {
        part: "window",
        times: &[0.1e-3, 16e-3, 120e-3],
        volts: &[0.0, 3.3],
        words: &[0, 1, 7, 0x10, 0x11, 0x13, 0x20, 0x21, 0x23, 0x42, 0x48, 0x65, 0x7e, 0x80],
    },
    Fuzzed {
        part: "hall",
        times: &[0.5e-3, 1e-3, 2.5e-3, 12.5e-3, 0.1, 0.5],
        volts: &[3.3],
        words: &[0x24, 0x00, 0x0b, 0x16, 0x2c, 0x06, 0x27, 0x37, 0x22, 0x36, 0xe0, 0x30, 0x93, 0xa2, 0x6d, 0x66, 0xf3, 0x2d, 0x41],
    },
    Fuzzed {
        part: "room",
        times: &[0.18e-3, 0.7e-3, 10.8e-3],
        volts: &[3.3],
        words: &[0x78, 0x66, 0x58, 0xe0, 0x60, 0x9c, 0x40, 0x1a, 0xb0, 0x98, 0x35, 0x17, 0x80, 0x5d, 0xef, 0xc8, 0x06],
    },
    Fuzzed {
        part: "nose",
        times: &[0.1e-3, 0.4e-3, 5e-3, 25e-3, 0.3],
        volts: &[1.8, 3.3],
        words: &[0x26, 0x0f, 0x80, 0x00, 0xa2, 0x66, 0x93, 0x28, 0x0e, 0x36, 0x15, 0x82, 0x06],
    },
    Fuzzed {
        part: "breath",
        times: &[1e-3, 30e-3, 0.4, 0.5, 5.0],
        volts: &[3.3, 5.0],
        words: &[0x21, 0xb1, 0xac, 0xec, 0x05, 0x3f, 0x86, 0xe4, 0xb8, 0xe0, 0x00, 0x24, 0x1d, 0x07, 0xe6, 0x48, 0x36, 0x46, 0x2f, 0x15],
    },
    Fuzzed { part: "big", times: &[1e-4, 5e-3, 10e-3], volts: &[0.0, 1.6, 3.3], words: &[0] },
    Fuzzed { part: "key", times: &[0.03, 0.06, 0.5, 6.0], volts: &[3.3], words: &[0] },
    Fuzzed { part: "slide", times: &[1e-3, 5e-3, 10e-3], volts: &[3.3], words: &[0] },
    Fuzzed { part: "knob", times: &[1e-3, 2.8e-3, 14e-3, 28e-3, 0.3], volts: &[3.3], words: &[0] },
    Fuzzed { part: "shift", times: &[2e-9, 3e-9], volts: &[2.4, 3.3, 5.0], words: &[0] },
    Fuzzed { part: "light", times: &[300e-9, 480e-9, 800e-9, 280e-6], volts: &[5.0], words: &[0] },
    Fuzzed { part: "reg", times: &[10e-3], volts: &[0.0, 2.5, 5.0], words: &[0] },
    Fuzzed { part: "low", times: &[10e-3], volts: &[0.0, 0.65, 1.2, 1.45], words: &[0] },
    Fuzzed { part: "high", times: &[10e-3], volts: &[5.0, 4.0, 3.7], words: &[0] },
    Fuzzed { part: "window_096", times: &[3e-6, 5e-3, 0.12], volts: &[0.0, 3.3], words: &[0x11, 0x29, 0x2a, 0x2c, 0x36, 0x3a] },
    Fuzzed { part: "window_114", times: &[3e-6, 5e-3, 0.12], volts: &[0.0, 3.3], words: &[0x11, 0x29, 0x2a, 0x2c, 0x36, 0x3a] },
    Fuzzed { part: "host", times: &[5e-3, 0.2], volts: &[0.0, 0.95, 4.6, 4.98], words: &[0] },
    Fuzzed {
        part: "env",
        times: &[10e-6, 1e-3, 8.3e-3, 0.11, 1.1],
        volts: &[3.3],
        words: &[0xfd, 0xf6, 0xe0, 0x89, 0x94, 0x39, 0x32, 0x2f, 0x24, 0x1e, 0x15],
    },
    Fuzzed {
        part: "body",
        times: &[1.5e-3, 2e-3, 7e-3, 15.5e-3, 0.124, 1.0],
        volts: &[1.6, 3.3],
        words: &[0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0f, 0x0c, 0x20, 0x22, 0x80, 0x10, 0x7f],
    },
    Fuzzed {
        part: "oled",
        times: &[25e-6, 8e-3, 11e-3, 0.1],
        volts: &[2.7, 3.3],
        words: &[
            0x00, 0x00, 0x00, 0x40, 0x80, 0xc0, 0x01, 0x05, 0x07, 0x10, 0x14, 0x3f, 0x7f, 0x20, 0x21, 0x22, 0x23, 0x26, 0x27, 0x29, 0x2a,
            0x2c, 0x2d, 0x2e, 0x2f, 0x81, 0x8d, 0xa0, 0xa1, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xad, 0xae, 0xaf, 0xb0, 0xb7, 0xc0, 0xc8,
            0xd3, 0xd5, 0xd6, 0xd9, 0xda, 0xdb, 0xe3,
        ],
    },
];

/// What `fuzz.c` has to know about a part.
fn fuzz_plan(d: &Design, id: PartId, own: &Fuzzed) -> String {
    let (def, part) = (d.def(id), &d.parts[id]);
    let knobs = def.stimuli.iter();
    let ranges = knobs.clone().map(|s| s.range.as_ref().map_or((0.0, 1.0), |r| (r.min, r.max)));
    let list = |kind: &str, name: &str, of: Vec<String>| {
        format!("enum {{ {name}S = {} }};\nstatic const {kind} {name}[] = {{{}0}};\n", of.len(), of.concat())
    };
    let numbers = |of: Vec<f64>| of.iter().map(|v| format!("{v:?}, ")).collect::<Vec<_>>();
    [
        format!("#define MODEL {}\n", def.behavior.as_ref().unwrap().symbol),
        format!("enum {{ PINS = {}, PORTS = {} }};\n", def.pins.len(), def.ports.len()),
        format!("enum {{ STIMULI = {}, VALUES = {} }};\n", def.stimuli.len(), values(&part.elements).count()),
        list("double", "PARAM", numbers(part.params.values().map(|q| q.value).collect())),
        list("double", "DEFAULT", numbers(knobs.map(|s| s.default.value).collect())),
        list("double", "LOW", numbers(ranges.clone().map(|r| r.0).collect())),
        list("double", "HIGH", numbers(ranges.map(|r| r.1).collect())),
        list("double", "TIME", numbers(own.times.to_vec())),
        list("double", "VOLT", numbers(own.volts.to_vec())),
        list("uint8_t", "WORD", own.words.iter().map(|w| format!("{w}, ")).collect()),
    ]
    .concat()
}

/// With the sanitizers if gcc is there, otherwise only for hangs and differences. A
/// variable without a value has another one in each of the two programs.
fn fuzz(part: &str, seed: u32, rounds: u32, events: u32) {
    let rig = Rig::new();
    let id = rig.part(part);
    let own = FUZZED.iter().find(|f| f.part == part).unwrap();
    let mut files = rig.sources(id);
    files.push(("plan.h".into(), fuzz_plan(&rig.design, id, own)));
    files.push(("test_fuzz.c".into(), include_str!("models/fuzz.c").into()));
    let args = [seed, rounds, events].map(|n| n.to_string());
    let said = ["-ftrivial-auto-var-init=zero", "-ftrivial-auto-var-init=pattern"].map(|flag| {
        let exe = rig.build_checked(&files, &[flag]).unwrap_or_else(|| rig.build(&files, &[flag]));
        let out = succeed(&exe, &args.each_ref().map(|a| a.as_str()));
        String::from_utf8(out.stdout).unwrap()
    });
    println!("{part}: {}", said[0].trim_end());
    assert_eq!(said[0], said[1], "{part}: something depends on a variable without a value");
}

/// A campaign of some minutes: `cargo test --test models -- --ignored`.
#[test]
#[ignore]
fn many_random_events_do_no_harm() {
    for f in FUZZED {
        fuzz(f.part, 2, 300, 3000);
    }
}
