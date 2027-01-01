//! From a project to the image that is flashed, and what people get wrong on
//! the way there.
mod cpu;
mod logged;

use nihilo_ir::{BehaviorKind, Design, Diag, Diags, McuInfo, Severity};
use nihilo_lang::{Project, Registry};
use nihilo_native::elf::Elf;
use nihilo_native::{Firmware, build_firmware};
use std::collections::BTreeSet;
use std::path::Path;

const CHIP: &str = "net V3 3.3V\nnet GND ground\nmcu: Small\nV3 -- mcu.VDD\nGND -- mcu.VSS\n";
const PARTS: &str = "env: Thermo\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c\n\
                     mcu.out(led, pin: P2) -- rled: Res(1k) -- GND\nmcu.in(level) -- rup: Res(10k) -- V3\nmcu.in(level) -- cs: Cap(100nF) -- GND\n";
const PAIR: &str = "net V3 3.3V\nnet GND ground\nhub: Small\nV3 -- hub.VDD\nGND -- hub.VSS\nradio: Small\nV3 -- radio.VDD\nGND -- radio.VSS\n\
                    hub.out(red) -- r: Res(1k) -- GND\nradio.out(green) -- g: Res(1k) -- GND\n";
const MAIN: &str = "int main(void) { return 0; }\n";

/// A project with a chip, a sensor, two resistors and a capacitor, and all .c
/// files as its firmware. What clang made before stays in its directory.
fn project(name: &str, files: &[(&str, &str)]) -> Project {
    let mut p = Project::detached();
    p.registry = Registry::default();
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cpu/registry"));
    p.root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(p.root.join("fw"));
    p.manifest.device.name = "tester".into();
    p.manifest.device.firmware = files.iter().map(|(n, _)| n.to_string()).filter(|n| n.ends_with(".c")).collect();
    files.iter().for_each(|(path, text)| write(&p, path, text));
    hardware(&mut p, &format!("{CHIP}{PARTS}"));
    p
}

/// The same, with nothing kept from earlier runs.
fn fresh(name: &str, files: &[(&str, &str)]) -> Project {
    cpu::directory(name);
    project(name, files)
}

fn write(p: &Project, path: &str, text: &str) {
    let path = p.root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn hardware(p: &mut Project, body: &str) {
    p.overlay.insert("hw/main.nhl".into(), format!("use chip/small\nuse sensor/thermo\ndevice Tester {{\n{body}}}\n"));
}

/// The chip with another linker script.
fn with_script(p: &mut Project, change: impl Fn(&str) -> String) {
    let mut chip = p.registry.get("chip/small").unwrap().clone();
    let text = change(chip.text("fw/link.ld").unwrap());
    chip.files.insert("fw/link.ld".into(), text.into_bytes().into());
    p.registry.insert(chip);
}

fn design(p: &Project) -> Design {
    let c = nihilo_lang::compile(p);
    c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0))
}

fn built(p: &Project) -> Firmware {
    build_firmware(p, &design(p)).unwrap_or_else(|e| panic!("{:#?}", e.0)).pop().expect("there is firmware")
}

fn line(d: &Diag) -> String {
    let place = d.span.as_ref().map_or(String::new(), |s| format!("{}:{}:{}: ", s.file, s.line, s.col));
    let severity = if d.severity == Severity::Error { "" } else { "warning: " };
    let help = d.help.as_ref().map_or(String::new(), |h| format!(" [{h}]"));
    format!("{} {severity}{place}{}{help}", d.code, d.message)
}
fn lines(d: &Diags) -> Vec<String> {
    d.0.iter().map(line).collect()
}

/// Everything that is wrong with a project, one line each.
fn complaints(p: &Project) -> Vec<String> {
    match build_firmware(p, &design(p)) {
        Ok(f) => panic!("no error in {}", f.first().map_or("nothing".into(), |f| f.elf.display().to_string())),
        Err(e) => lines(&e),
    }
}

fn info(d: &mut Design) -> &mut McuInfo {
    let chip = d.mcus().next().unwrap();
    let def = d.parts[chip].def;
    match &mut d.defs[def].behavior.as_mut().unwrap().kind {
        BehaviorKind::Mcu(info) => info,
        BehaviorKind::Device => panic!("not a microcontroller"),
    }
}

/// What the firmware writes to the console of the made-up chip.
fn output(f: &Firmware) -> String {
    let exe = cpu::simulator("rv32ec", f, &[]);
    let out = cpu::limited(&mut std::process::Command::new(exe), 20);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Every way a source can hear of the device and of other files.
#[test]
fn a_chip_that_takes_no_program_into_its_ram_is_named() {
    let mut p = project("to-the-ram", &[("fw/main.c", MAIN)]);
    p.manifest.device.memory = nihilo_lang::FirmwareMemory::Ram;
    assert_eq!(
        complaints(&p),
        [
            "C050 nihilo.toml wants the firmware in the RAM, but Small takes no program there [take out `memory = \"ram\"`: then it is flashed]"
        ]
    );
}

#[test]
fn all_that_firmware_sees() {
    let main = r#"
#include "board.h"
#include "hal.h"
#include "thermo.h"
#include "ui/text.h"

extern uint8_t hal_remapped;
volatile uint32_t started = 7, never;
const char *name = BOARD_NAME " " BOARD_VERSION;

int main(void) {
    show(name);
    show(LANGUAGE);
    number("rled", BOARD_RLED_OHMS);
    number("cs", BOARD_CS_PICOFARADS);
    number("supply", BOARD_V3_MILLIVOLTS);
    number("remapped", hal_remapped);
    number("speed", BOARD_BUS_HERTZ);
    number("temperature", (uint32_t)thermo_read(BOARD_BUS, BOARD_ENV_ADDRESS));
    number("started", started + never);
    number("float", (uint32_t)((float)started * 1.5f / 0.25f));
    number("wide", (uint32_t)(((uint64_t)started << 40) / (started + 3)));
    hal_pin_write(BOARD_LED, true);
    show(__FILE__);
    return 0;
}
"#;
    let text = r#"
#include "text.h"
#include "../numbers.h"
#include WAY_OUT

void show(const char *text) {
    say(text);
    say("\n");
}
void number(const char *name, uint32_t value) {
    char digits[11];
    say(name);
    say("=");
    say(decimal(digits, value));
    say("\n");
}
"#;
    let numbers = r#"
#include <stdint.h>
static inline char *decimal(char *to, uint32_t value) {
    char *at = to + 10;
    *at = 0;
    do
        *--at = (char)('0' + value % 10);
    while (value /= 10);
    return at;
}
"#;
    let mut p = project(
        "firmware-sees",
        &[
            ("fw/main.c", main),
            ("fw/ui/text.c", text),
            ("fw/ui/text.h", "#include <stdint.h>\nvoid show(const char *text);\nvoid number(const char *name, uint32_t value);\n"),
            ("fw/ui/out.h", "#include \"hal.h\"\n#define say(text) hal_uart_puts(0, text)\n"),
            ("fw/numbers.h", numbers),
        ],
    );
    p.manifest.device.version = "0.1 \"beta\" \u{e9}??/".into();
    p.manifest.device.defines =
        [("LANGUAGE", "\"caf\u{e9}, \\\"tea\\\"\""), ("WAY_OUT", "\"out.h\"")].map(|(n, v)| (n.into(), v.into())).into();
    let mut expected = format!("tester {}\ncaf\u{e9}, \"tea\"\n", p.manifest.device.version);
    let d = design(&p);
    let speed = d.buses.iter().find_map(|b| b.hertz).unwrap();
    let address = 0x44;
    let temperature = 3 * (address + 1 /* the pin of the clock */ + 1);
    expected += &format!("rled=1000\ncs=100000\nsupply=3300\nremapped=2\nspeed={speed}\ntemperature={temperature}\n");
    expected += &format!("started=7\nfloat=42\nwide={}\nCfw/main.c\n", (7u64 << 40) as u32 as u64 + ((7u64 << 40) / 10) % (1 << 32));
    let f = built(&p);
    assert_eq!(lines(&f.warnings), [""; 0]);
    assert_eq!(output(&f), expected);
    assert_eq!((f.base, f.flash_bytes as usize), (0x10000, f.image.len()));
    // Two initialised words, a pointer among them, and one that starts as zero;
    // the HAL has a byte.
    assert_eq!(f.ram_bytes, 16);
    let sha256: String = nihilo_native::cc::hash([&f.image[..]]);
    assert_ne!(f.sha256, sha256, "that hash has the length in it");
    assert_eq!(f.sha256.len(), 64);
}

/// The front end lets no such names pass, but designs may come from elsewhere.
#[test]
fn names_that_end_a_comment() {
    let main = "#include \"hal.h\"\n#include \"board.h\"\nint main(void) { hal_pin_write(BOARD_LED, true); return 0; }\n";
    let p = project("firmware-comment", &[("fw/main.c", main)]);
    let mut d = design(&p);
    let usual = build_firmware(&p, &d).unwrap().remove(0);
    d.parts.iter_mut().for_each(|part| part.path = format!("/*{}*/", part.path));
    let f = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", lines(&e))).remove(0);
    assert_eq!((lines(&f.warnings), f.image), (vec![], usual.image));
}

/// Image and hash as other tools make them from the same program.
#[test]
fn others_flash_the_same() {
    let tools = (cpu::referee(&["llvm-objcopy", "llvm-objcopy-18"]), cpu::referee(&["sha256sum"]));
    let (Some(objcopy), Some(sha256sum)) = tools else { return };
    let mut gaps = 0;
    for length in 1..=4 {
        let main = format!(
            "const char odd[{length}] = {{1, 2, 3, 4}};\nint numbers[3] = {{5, 6, 7}};\nint zeros[10];\n\
             int main(void) {{ volatile int i = 0; return odd[i] + numbers[i] + zeros[i]; }}\n"
        );
        let mut p = project("firmware-others", &[("fw/main.c", &main)]);
        // The start values of variables lie at a multiple of 4, wherever the code
        // ends.
        with_script(&mut p, |s| s.replacen(" . = ALIGN(4); } > FLASH", " } > FLASH", 1));
        let f = built(&p);
        let file = f.elf.with_extension("bin").display().to_string();
        cpu::run(&objcopy, &["-O", "binary", "--gap-fill", "0xff", &f.elf.display().to_string(), &file]);
        assert!(f.image == std::fs::read(&file).unwrap(), "{length}");
        let said = String::from_utf8(cpu::run(&sha256sum, &[&file]).stdout).unwrap();
        assert_eq!(said.split_whitespace().next(), Some(f.sha256.as_str()));
        gaps += usize::from(f.image[..f.image.len() - 12].ends_with(&[0xff]));
    }
    assert!(gaps > 0, "nothing to fill");
}

#[test]
fn nothing_to_build() {
    let mut p = project("firmware-none", &[]);
    assert!(build_firmware(&p, &design(&p)).unwrap().is_empty(), "no sources");
    hardware(&mut p, "net V3 3.3V\nnet GND ground\nV3 -- r: Res(1k) -- GND\n");
    assert!(build_firmware(&p, &design(&p)).unwrap().is_empty(), "no microcontroller");
    assert!(!p.build_dir().exists());
}

/// Name and text.
type Files<'a> = &'a [(&'a str, &'a str)];

/// Each with everything that is said about it.
#[test]
fn mistakes_in_sources() {
    let cases: &[(Files, &[&str])] = &[
        (
            &[("fw/main.c", "int main(void) {\n    return 0\n}\n"), ("fw/b.c", "int f(void) { return x; }\n")],
            &["S010 fw/main.c:2:13: expected ';' after return statement", "S010 fw/b.c:1:22: use of undeclared identifier 'x'"],
        ),
        (
            &[("fw/a.c", "int x;\n")],
            &["S010 nothing defines `main` [one of the sources has to define `int main(void)`; chip/small/fw/start.c uses it]"],
        ),
        (
            &[("fw/main.c", "int helper(int);\n\nint main(void) { return helper(3); }\n")],
            &["S010 fw/main.c:3:25: nothing defines `helper` [a source that defines it may be missing in `firmware` in nihilo.toml]"],
        ),
        (
            &[
                ("fw/main.c", "int helper(void);\nint main(void) { return helper(); }\n"),
                ("fw/b.c", "static int helper(void) { return 1; }\nint b(void) { return helper(); }\n"),
            ],
            &["S010 fw/main.c:2:25: nothing defines `helper` [`helper` is there, but static or under a condition]"],
        ),
        (
            &[("fw/main.c", "#include \"hal.h\"\nint main(void) {\n    hal_delay_us(3);\n    return 0;\n}\n")],
            &["S010 fw/main.c:3:5: nothing defines `hal_delay_us` [hal.h declares it, but package `chip/small` does not have it]"],
        ),
        (
            &[("fw/main.c", "long double x;\nint main(void) { return (int)(x * x); }\n")],
            &[
                "S010 nothing defines `__fixtfsi` [clang calls it for something the processor cannot do; there is no long double, half precision, complex or atomic type; fw/main.c uses it]",
                "S010 nothing defines `__multf3` [clang calls it for something the processor cannot do; there is no long double, half precision, complex or atomic type; fw/main.c uses it]",
            ],
        ),
        (
            &[
                ("fw/main.c", MAIN),
                ("fw/b.c", "extern int buffer[4];\nint buffer[4];\nint main(void) { return buffer[1]; }\n"),
                ("fw/c.c", "int buffer[4];\n"),
                // Nobody else sees this one.
                ("fw/d.c", "static int buffer[4];\nint *d(void) { return buffer; }\n"),
            ],
            &[
                "S010 fw/b.c:3:5: `main` is defined more than once: fw/main.c:1, fw/b.c:3 [rename one of them, or make it static if only its own file uses it]",
                "S010 fw/c.c:1:5: `buffer` is defined more than once: fw/b.c:2, fw/c.c:1 [rename one of them, or make it static if only its own file uses it]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"hal.h\"\nuint32_t hal_micros(void) { return 0; }\nint main(void) { return (int)hal_micros(); }\n")],
            &[
                "S010 fw/main.c:2:10: `hal_micros` is defined more than once: chip/small/fw/hal.c, fw/main.c:2 [rename one of them, or make it static if only its own file uses it]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"screen.h\"\nint main(void) { return 0; }\n")],
            &[
                "S010 fw/main.c:1:10: 'screen.h' file not found [there are board.h, hal.h, thermo.h, and your own files relative to the one that includes them]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"thermo_table.h\"\nint main(void) { return 0; }\n")],
            &["S010 fw/main.c:1:10: 'thermo_table.h' file not found [package `sensor/thermo` has it for its own use]"],
        ),
        (
            &[("fw/main.c", "#include <string.h>\nint main(void) { return 0; }\n")],
            &[
                "S010 fw/main.c:1:10: 'string.h' file not found [there is no C library. Include \"hal_text.h\": it declares memcpy, memmove, memset and memcmp and has the length of a text, comparing, and numbers to text and back; of math.h there are sqrtf and fmaf, which need a declaration]",
            ],
        ),
        (
            &[("fw/main.c", "int printf(const char *, ...);\nint main(void) {\n    printf(\"x\");\n    return 0;\n}\n")],
            &[
                "S010 fw/main.c:3:5: nothing defines `printf` [text leaves through a serial port, hal_uart_puts(BOARD_.., text), as `nihilo explain example` shows; there is no C library. Include \"hal_text.h\": it declares memcpy, memmove, memset and memcmp and has the length of a text, comparing, and numbers to text and back; of math.h there are sqrtf and fmaf, which need a declaration]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"board.h\"\nint main(void) { return BOARD_RLED_OHM; }\n")],
            &["S010 fw/main.c:2:25: use of undeclared identifier 'BOARD_RLED_OHM' [board.h has BOARD_RLED_OHMS]"],
        ),
        (
            &[("fw/main.c", "#include \"board.h\"\nint main(void) { return BOARD_LVL + BOARD_SPEED; }\n")],
            &[
                "S010 fw/main.c:2:25: use of undeclared identifier 'BOARD_LVL' [board.h has BOARD_LEVEL]",
                "S010 fw/main.c:2:37: use of undeclared identifier 'BOARD_SPEED' [board.h has BOARD_BUS, BOARD_LED, BOARD_LEVEL, BOARD_REMAP_I2C1, BOARD_BUS_HERTZ, BOARD_ENV_ADDRESS, BOARD_BUS_R_SCL_OHMS, BOARD_BUS_R_SDA_OHMS, BOARD_CS_PICOFARADS, BOARD_RLED_OHMS, BOARD_RUP_OHMS, BOARD_V3_MILLIVOLTS]",
            ],
        ),
        (
            &[("fw/main.c", "int main(void) {\n    digitalWrite(1, 1);\n    hal_delay_ms(5);\n    return 0;\n}\n")],
            &[
                "S010 fw/main.c:2:5: call to undeclared function 'digitalWrite'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [here it is hal_pin_write(); `nihilo explain hal` has all functions]",
                "S010 fw/main.c:3:5: call to undeclared function 'hal_delay_ms'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [here it is hal_sleep_ms(); `nihilo explain hal` has all functions]",
            ],
        ),
        (
            &[(
                "fw/main.c",
                "#include \"hal.h\"\nint main(void) {\n    hal_pin_mode(1, HAL_OUTPUT);\n    hal_pin_set(1, 1);\n    \
                 hal_spi_write(1);\n    return 0;\n}\n",
            )],
            &[
                "S010 fw/main.c:3:21: use of undeclared identifier 'HAL_OUTPUT'; did you mean 'HAL_OUT'?",
                "S010 fw/main.c:4:5: call to undeclared function 'hal_pin_set'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [hal.h has hal_pin_mode, hal_pin_read, hal_pin_write]",
                "S010 fw/main.c:5:5: call to undeclared function 'hal_spi_write'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [hal.h has no such thing]",
            ],
        ),
        (
            &[("fw/main.c", "int main(void) {\n    hal_delay_us(3);\n    return 0;\n}\n")],
            &[
                "S010 fw/main.c:2:5: call to undeclared function 'hal_delay_us'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [include \"hal.h\"]",
            ],
        ),
        // What this chip lacks has a header that says so.
        (
            &[("fw/main.c", "#include \"hal.h\"\nint main(void) {\n    hal_can_send(0, 0);\n    return 0;\n}\n")],
            &[
                "S010 fw/main.c:3:5: call to undeclared function 'hal_can_send'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [include \"hal_can.h\"]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"hal_dac.h\"\nint main(void) { return 0; }\n")],
            &["S010 hal_dac.h:10:2: \"this chip has no analog output\""],
        ),
        (
            &[("fw/main.c", "#include \"hal_cam.h\"\nint main(void) { return 0; }\n")],
            &[
                "S010 fw/main.c:1:10: 'hal_cam.h' file not found [there are board.h, hal.h, hal_can.h, hal_dac.h, hal_encoder.h, hal_half.h, hal_i2s.h, hal_motor.h, hal_sleep.h, hal_spi.h, hal_store.h, hal_text.h, hal_timer.h, hal_usb.h, thermo.h, and your own files relative to the one that includes them]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"board.h\"\nint main(void) { return BOARD_LED; }\n")],
            &[
                "S010 fw/main.c:2:25: call to undeclared function 'HAL_PIN'; ISO C99 and later do not support implicit function declarations [-Wimplicit-function-declaration] [include \"hal.h\"]",
                "S010 fw/main.c:2:25: use of undeclared identifier 'P2'",
            ],
        ),
        (
            &[("fw/main.c", "const char *a = __DATE__;\nint main(void) { return *a; }\n")],
            &["S010 fw/main.c:1:17: expansion of date or time macro is not reproducible [-Werror,-Wdate-time]"],
        ),
        (
            &[("fw/main.c", "#include \"board.h\"\nint main(void) { return 0; }\n"), ("fw/board.h", ""), ("fw/thermo.h", "")],
            &["S010 fw/main.c:1:1: `fw/board.h` hides the `board.h` that comes from Nihilo [delete your copy, or give it another name]"],
        ),
        (
            &[("fw/main.c", "\n#include \"thermo.h\"\nint main(void) { return 0; }\n"), ("fw/thermo.h", "")],
            &[
                "S010 fw/main.c:2:1: `fw/thermo.h` hides the `thermo.h` that comes from a package, as `sensor/thermo/thermo.h` [delete your copy, or give it another name]",
            ],
        ),
        (
            &[("fw/main.c", "#include \"../../firmware-elsewhere.h\"\nint main(void) { return 0; }\n")],
            &["S010 fw/main.c:1:1: `../../firmware-elsewhere.h` does not lie in the project [copy it into the project]"],
        ),
        (
            &[("fw/main.c", "int main(void) { return 0; }\n__asm__(\".incbin \\\"font.bin\\\"\");\n")],
            &["S010 fw/main.c:2:1: `.incbin` is not supported [write the bytes into an array: `const uint8_t font[] = { .. };`]"],
        ),
        (&[("fw/main.c", "#include \"main.c\"\nint main(void) { return 0; }\n")], &["S010 fw/main.c:1:10: #include nested too deeply"]),
        (
            &[(
                "fw/main.c",
                "const char big[70000] = {1};\nchar ram[40000];\nint main(void) { ram[main()] = 1; return big[main()] + ram[5]; }\n",
            )],
            &[
                "S012 the firmware needs 40004 bytes of RAM, the chip has 32768 [save 7236 bytes, or take a larger chip]",
                "S012 the firmware needs",
            ],
        ),
    ];
    std::fs::write(Path::new(env!("CARGO_TARGET_TMPDIR")).join("firmware-elsewhere.h"), "").unwrap();
    for (files, expected) in cases {
        let found = complaints(&project("firmware-mistakes", files));
        let agree =
            found.len() == expected.len() && found.iter().zip(*expected).all(|(f, e)| f == e || f.starts_with(e) && e.ends_with("needs"));
        assert!(agree, "{found:#?}\ninstead of {expected:#?}");
    }
}

#[test]
fn mistakes_in_the_manifest() {
    let mut p = project("firmware-manifest", &[("fw/main.c", MAIN), ("fw/other.c", "int other;\n"), ("fw/other.h", "")]);
    std::fs::write(p.root.join("fw/latin.c"), b"// caf\xe9\nint main(void) { return 0; }\n").unwrap();
    std::fs::create_dir_all(p.root.join("fw/directory.c")).unwrap();
    let cases: &[(&[&str], &[&str])] = &[
        (
            &["fw/main.c", "fw/screen.c"],
            &[
                "T001 cannot read fw/screen.c: No such file or directory (os error 2) [`firmware` in nihilo.toml lists the sources; not listed so far: fw/latin.c, fw/other.c]",
            ],
        ),
        (
            &["fw/other.h", "fw/main", "fw/main.cpp"],
            &[
                "E002 `firmware` in nihilo.toml: `fw/other.h` is a header [list the .c files only; headers are found by themselves]",
                "E002 `firmware` in nihilo.toml: `fw/main` is not a C source [firmware consists of .c files, or of one finished image, a .bin file]",
                "E002 `firmware` in nihilo.toml: `fw/main.cpp` is not a C source [firmware consists of .c files, or of one finished image, a .bin file]",
            ],
        ),
        (
            &["fw/main.c", "fw/old.bin"],
            &["E002 `firmware` in nihilo.toml: `fw/old.bin` is a finished image [list nothing else, or the .c files it is made from]"],
        ),
        (&["fw/main.c", "./fw/main.c"], &["E002 `firmware` in nihilo.toml: `./fw/main.c` is there twice"]),
        (&["../main.c"], &["E002 `firmware` in nihilo.toml: `../main.c` does not lie in the project [copy it into the project]"]),
        (&["/tmp/main.c"], &["E002 `firmware` in nihilo.toml: `/tmp/main.c` does not lie in the project [copy it into the project]"]),
        (&["fw/directory.c"], &["T001 cannot read fw/directory.c: Is a directory (os error 21)"]),
        (
            &["fw/latin.c"],
            &[
                "T001 cannot read fw/latin.c: stream did not contain valid UTF-8 [save it in the encoding UTF-8; most likely a comment has other letters]",
            ],
        ),
    ];
    for (listed, expected) in cases {
        p.manifest.device.firmware = listed.iter().map(|f| f.to_string()).collect();
        let found = complaints(&p);
        assert_eq!(found, *expected);
    }

    p.manifest.device.firmware = vec!["fw/main.c".into()];
    let defines = [("BOARD_LED", "1"), ("two words", "1"), ("1ST", ""), ("LINES", "a\nb"), ("", "1")];
    p.manifest.device.defines = defines.map(|(n, v)| (n.into(), v.into())).into();
    let expected = [
        "E002 `defines` in nihilo.toml: `` cannot be the name of a macro",
        "E002 `defines` in nihilo.toml: `1ST` cannot be the name of a macro",
        "E002 `defines` in nihilo.toml: `BOARD_LED` belongs to board.h [names with BOARD_ come from the hardware source]",
        "E002 `defines` in nihilo.toml: the value of `LINES` is more than one line",
        "E002 `defines` in nihilo.toml: `two words` cannot be the name of a macro",
    ];
    assert_eq!(complaints(&p), expected);
}

/// The image alone, as somebody finds it on a chip or in a factory's folder.
#[test]
fn a_finished_image() {
    let text = "#include \"board.h\"\n#include \"hal.h\"\nint main(void) { hal_pin_write(BOARD_LED, BOARD_RLED_OHMS > 0); return 0; }\n";
    let mut p = project("firmware-image", &[("fw/main.c", text)]);
    let of_sources = built(&p);
    assert!(of_sources.value_parts.len() == 1 && !of_sources.image.is_empty());
    std::fs::write(p.root.join("fw/main.bin"), &of_sources.image).unwrap();
    p.manifest.device.firmware = vec!["fw/main.bin".into()];
    let f = built(&p);
    assert!(f.image == of_sources.image && f.sha256 == of_sources.sha256 && f.base == of_sources.base);
    assert_eq!((f.flash_bytes, f.ram_bytes, f.value_parts.len(), f.warnings.0.len()), (of_sources.flash_bytes, 0, 0, 0));
    // Other people's tools can read what stands for the sources.
    let elf = Elf::parse(&std::fs::read(&f.elf).unwrap()).unwrap();
    let all = f.image.len() as u32;
    assert_eq!((elf.entry, elf.segments.len(), elf.segments[0].size), (f.base, 1, all));
    assert_eq!(
        elf.symbols.iter().map(|s| (s.name.as_str(), s.address, s.size, s.function)).collect::<Vec<_>>()[1],
        ("image", f.base, all, true)
    );

    let plain = "it has to hold the bytes of the flash and nothing else; `objcopy -O binary` makes such a file";
    let wrong = |bytes: &[u8]| {
        std::fs::write(p.root.join("fw/main.bin"), bytes).unwrap();
        complaints(&p)
    };
    assert_eq!(wrong(b""), ["E002 `firmware` in nihilo.toml: `fw/main.bin` is empty"]);
    for other in [std::fs::read(&of_sources.elf).unwrap(), b":100000006F00800A000000000000000000000000D6\r\n:00000001FF\r\n".to_vec()] {
        assert_eq!(wrong(&other), [format!("E002 `firmware` in nihilo.toml: `fw/main.bin` is not a plain image [{plain}]")]);
    }
    assert!(wrong(&[0xff; 1 << 20])[0].starts_with("S012 the firmware needs 1048576 bytes of flash"));
    p.manifest.device.firmware = vec!["fw/gone.bin".into()];
    assert_eq!(complaints(&p), ["T001 cannot read fw/gone.bin: No such file or directory (os error 2)"]);
}

/// Numbers up to which it fits, by building it.
#[test]
fn full_memories() {
    let source = |flash: u32, ram: u32| {
        format!(
            "const unsigned char big[{flash}] = {{1}};\nunsigned char ram[{ram}];\n\
             int main(void) {{ volatile int i = 5; ram[i] = big[i]; return ram[i + 1]; }}\n"
        )
    };
    let mut p = project("firmware-memories", &[("fw/main.c", &source(100, 100))]);
    let mut with = |flash, ram| {
        p.overlay.insert("fw/main.c".into(), source(flash, ram));
        build_firmware(&p, &design(&p))
    };
    let f = with(100, 100).unwrap().remove(0);
    let (flash_left, ram_left) = (0x10000 - f.flash_bytes, 0x8000 - f.ram_bytes);
    let full = with(100 + flash_left, 100 + ram_left).unwrap().remove(0);
    assert_eq!((full.flash_bytes, full.ram_bytes), (0x10000, 0x8000));
    let over = with(100 + flash_left + 4, 100 + ram_left + 8).unwrap_err();
    let expected = [
        "S012 the firmware needs 32776 bytes of RAM, the chip has 32768 [save 8 bytes, or take a larger chip]",
        "S012 the firmware needs 65540 bytes of flash, the chip has 65536 [save 4 bytes, or take a larger chip]",
    ];
    assert_eq!(lines(&over), expected);
    assert_eq!(over.0[1].data, serde_json::json!({ "memory": "flash", "needed": 65540, "available": 65536 }));
}

/// The messages of the linker name a region, and vendors call them what they like.
#[test]
fn memories_with_other_names() {
    let main = "const char big[70000] = {1};\nchar ram[40000];\nint main(void) { ram[main()] = 1; return big[main()] + ram[5]; }\n";
    let usual = project("firmware-regions", &[("fw/main.c", main)]);
    let mut p = usual.clone();
    with_script(&mut p, |s| {
        s.replace("FLASH", "PROGRAM").replace("RAM (rwx)", "DATA (rwx)").replace("> RAM", "> DATA").replace("(RAM)", "(DATA)")
    });
    let found = complaints(&p);
    assert_eq!(found, complaints(&usual));
    assert!(found.len() == 2 && found[0].contains(" bytes of RAM, the chip has 32768 "), "{found:#?}");
}

/// Some packages keep a part of the flash for settings or a boot loader.
#[test]
fn a_part_of_the_memory() {
    let with = |table: u32, region: &str| {
        let main = format!("const char big[{table}] = {{1}};\nint main(void) {{ return big[main()]; }}\n");
        let mut p = project("firmware-part", &[("fw/main.c", &main)]);
        with_script(&mut p, |s| s.replace("ORIGIN = 0x10000, LENGTH = 64K", region));
        p
    };
    let needed = built(&with(1000, "ORIGIN = 0x10000, LENGTH = 63K")).flash_bytes + 69000;
    let too_large = |what: &str, room: u32| {
        format!("S012 the firmware needs {needed} bytes of flash, {what} [save {} bytes, or take a larger chip]", needed - room)
    };
    for (region, room) in [
        ("ORIGIN = 0x10000, LENGTH = 63K", 0xfc00),
        ("ORIGIN = 0x10000, LENGTH = 64K - 0x400 /* settings */", 0xfc00),
        ("ORIGIN = 0x11000, LENGTH = 61440", 0xf000),
    ] {
        let what = format!("the linker script leaves it {room} of 65536");
        assert_eq!(complaints(&with(70000, region)), [too_large(&what, room)], "{region}");
    }
    let longer = with(70000, "ORIGIN = 0x10000, LENGTH = 66K");
    assert_eq!(complaints(&longer), [too_large("the chip has 65536", 0x10000)]);
    // Only the linker knows how long this one is.
    let more = needed - 0x10000;
    let expected = format!(
        "S012 the firmware needs {more} bytes of flash more than there are in `FLASH` of the linker script [save {more} bytes, or take a larger chip]"
    );
    assert_eq!(complaints(&with(70000, "ORIGIN = 0x10000, LENGTH = 2 * 32K")), [expected]);
}

/// Linker scripts of vendors put the stack to the end of the RAM.
#[test]
fn a_stack_of_fixed_size() {
    let with = |table: u32, stack: &str| {
        let main = format!("char ram[{table}];\nint main(void) {{ return ram[main()]; }}\n");
        let mut p = project("firmware-fixed", &[("fw/main.c", &main)]);
        let stack = format!(".stack ORIGIN(RAM) + LENGTH(RAM) - 256 (NOLOAD) : {{ . = . + {stack}; }} > RAM\n");
        let small = "RAM2 (rwx) : ORIGIN = 0x20000000, LENGTH = 1K\n    RAM (rwx)";
        with_script(&mut p, |s| s.replace("_data_kept =", &format!("{stack}_data_kept =")).replace("RAM (rwx)", small));
        p
    };
    let needed = built(&with(1000, "256")).ram_bytes + 31868;
    // Both do not fit; the stack comes last, but the table needs more.
    let expected =
        format!("S012 the firmware needs {needed} bytes of RAM, the chip has 32768 [save {} bytes, or take a larger chip]", needed - 32768);
    assert_eq!(complaints(&with(32868, "260")), [expected]);
    let expected = "S010 the sections `.bss` and `.stack` overlap [the firmware needs more memory than there is between them, or the \
                    linker script of `chip/small` puts both to the same place]";
    assert_eq!(complaints(&with(32600, "256")), [expected]);
    // Others only ask whether enough is left.
    let mut p = with(32000, "256");
    with_script(&mut p, |s| {
        s.to_string() + "ASSERT(LENGTH(RAM) - SIZEOF(.bss) >= 1K, \"less than 1024 bytes of RAM are left for the stack\")\n"
    });
    assert_eq!(complaints(&p), ["S010 less than 1024 bytes of RAM are left for the stack"]);
}

/// Linker scripts of vendors keep room for heap and stack, which is not static
/// data.
#[test]
fn room_for_the_stack() {
    let plain = project("firmware-room", &[("fw/main.c", "int zeros[10];\nint main(void) { return zeros[3]; }\n")]);
    let mut p = plain.clone();
    with_script(&mut p, |s| {
        let room = ".heap (NOLOAD) : { . = . + 1K; } > RAM\n.stack ORIGIN(RAM) + LENGTH(RAM) - 256 (NOLOAD) : { . = . + 256; } > RAM\n";
        s.replace("_data_kept =", &format!("{room}_data_kept ="))
    });
    let (plain, f) = (built(&plain), built(&p));
    let elf = Elf::parse(&std::fs::read(&f.elf).unwrap()).unwrap();
    let room = |name: &str| elf.sections.iter().find(|s| s.name == name).map(|s| (s.address, s.size));
    assert_eq!(room(".stack"), Some((0x2000_7f00, 256)));
    assert_eq!(room(".heap"), Some((0x2000_0000 + f.ram_bytes, 1024)));
    assert_eq!((f.ram_bytes, f.image), (plain.ram_bytes, plain.image));
}

/// The place in the text as it is now, also when the object comes from an
/// earlier one.
#[test]
fn warnings_reach_the_user() {
    // clang keeps at most eight empty lines, so both comments give the same text.
    let words = |n| "// Words.\n".repeat(n);
    let text = "#include \"board.h\"\nint main(void) {\n    int unused;\n    return 0;\n}\n";
    let mut p = fresh("firmware-warnings", &[("fw/main.c", &(words(10) + text)), ("fw/b.c", "int f(int a) { return 1; }\n")]);
    let b = "S010 warning: fw/b.c:1:11: unused parameter 'a' [-Wunused-parameter]";
    let expected = |line| [format!("S010 warning: fw/main.c:{line}:9: unused variable 'unused' [-Wunused-variable]"), b.to_string()];
    let first = built(&p);
    assert_eq!(lines(&first.warnings), expected(13));
    p.overlay.insert("fw/main.c".into(), words(20) + text);
    let second = built(&p);
    assert_eq!(first.elf, second.elf);
    assert_eq!(lines(&second.warnings), expected(23));
    p.overlay.insert("fw/main.c".into(), text.replace("int unused;", ""));
    assert_eq!(lines(&built(&p).warnings), [b]);
}

/// Text in memory counts instead of the file, and needs none.
#[test]
fn a_change_before_it_is_made() {
    let mut p = project(
        "firmware-overlay",
        &[("fw/main.c", "#include \"answer.h\"\nint main(void) { return ANSWER; }\n"), ("fw/answer.h", "#define ANSWER 42\n")],
    );
    let before = built(&p);
    p.overlay.insert("fw/answer.h".into(), "#define ANSWER 43\n".into());
    let after = built(&p);
    assert_ne!(before.image, after.image);
    p.overlay.insert("fw/main.c".into(), "#include \"more/new.h\"\nint main(void) { return ANSWER; }\n".into());
    p.overlay.insert("fw/more/new.h".into(), "#include \"../answer.h\"\n".into());
    assert_eq!(built(&p).image, after.image);
    // Which file it is only the preprocessor knows.
    p.overlay.insert("fw/main.c".into(), "#define NAME \"new.h\"\n#include NAME\nint main(void) { return ANSWER; }\n".into());
    p.overlay.insert("fw/new.h".into(), "#define ANSWER 43\n".into());
    assert_eq!(built(&p).image, after.image);
    assert_eq!(std::fs::read_to_string(p.root.join("fw/answer.h")).unwrap(), "#define ANSWER 42\n");
}

/// As editors and people elsewhere write it: a mark for the byte order, comments
/// around the name, lines that end with two characters.
#[test]
fn unusual_ways_to_include() {
    for main in [
        "\u{feff}#include \"answer.h\"\nint main(void) { return ANSWER; }\n",
        "/* The answer. */ #include \"answer.h\" /* why not */\nint main(void) { return ANSWER; }\n",
        "/* The\n   answer. */ #include \"answer.h\"\nint main(void) { return ANSWER; }\n",
        "#include /* the */ \"answer.h\"\nint main(void) { return ANSWER; }\n",
        "#include \\\n\"answer.h\"\nint main(void) { return ANSWER; }\n",
        "#include \\\r\n\"answer.h\"\r\nint main(void) { return ANSWER; }\r\n",
        "#define FIRST 1\r\n#include \"answer.h\"\r\nint main(void) { return ANSWER; }\r\n",
        "  #\tinclude\t\"answer.h\"\nint main(void) { return ANSWER; }\n",
    ] {
        let p = project("firmware-includes", &[("fw/main.c", main), ("fw/answer.h", "\u{feff}#define ANSWER 42\n")]);
        let f = build_firmware(&p, &design(&p)).map(|f| f.iter().map(|f| lines(&f.warnings)).collect::<Vec<_>>());
        assert_eq!(f.map_err(|e| lines(&e)), Ok(vec![Vec::new()]), "{main:?}");
    }
    // Headers of vendors often come in the encoding of their country.
    let p = project("firmware-includes", &[("fw/main.c", "\n#include \"latin.h\"\nint main(void) { return 0; }\n")]);
    std::fs::write(p.root.join("fw/latin.h"), b"// caf\xe9\n").unwrap();
    let [found] = &complaints(&p)[..] else { panic!("one complaint is enough") };
    assert!(
        found.starts_with("T001 fw/main.c:2:1: cannot read fw/latin.h: ") && found.contains("[save it in the encoding UTF-8;"),
        "{found}"
    );
}

/// What does not lie in the project may change without anybody noticing.
#[test]
fn files_from_elsewhere() {
    let outside = Path::new(env!("CARGO_TARGET_TMPDIR")).join("firmware-outside.h");
    std::fs::write(&outside, "#define ANSWER 42\n").unwrap();
    let o = outside.display();
    for first in [
        format!("#include <{o}>"),
        format!("#define F \"{o}\"\n#include F"),
        format!("#inc\\\nlude \"{o}\""),
        format!("%:include \"{o}\""),
        format!("#include_next \"{o}\""),
    ] {
        let p = project("firmware-elsewhere", &[("fw/main.c", &format!("{first}\nint main(void) {{ return ANSWER; }}\n"))]);
        // Also when the preprocessor has been there before.
        for _ in 0..2 {
            let found = complaints(&p);
            assert_eq!(found, [format!("S010 fw/main.c includes `{o}`, which does not lie in the project [copy it into the project]")]);
        }
    }
    for (first, directive) in [
        (format!("__asm__(\".include \\\"{o}\\\"\");"), ".include"),
        (format!("__asm__(\".inc\" \"bin \\\"{o}\\\"\");"), ".incbin"),
        (format!("__asm__(\"nop; .\\x49NCBIN \\\"{o}\\\"\");"), ".incbin"),
    ] {
        let p = project("firmware-elsewhere", &[("fw/main.c", &format!("{first}\n{MAIN}"))]);
        let found = complaints(&p);
        assert!(found.len() == 1 && found[0].contains(&format!("`{directive}` is not supported")), "{found:?}");
    }
    let talk = "const char *talk(void) { __asm__(\"nop\"); return \".include and .inc\" \"bin\"; }\n";
    built(&project("firmware-elsewhere", &[("fw/main.c", &format!("#include <stdint.h>\n{talk}{MAIN}"))]));
}

/// The parts whose value a source depends on, by their paths.
#[test]
fn values_in_use() {
    let cases: &[(&str, &[&str])] = &[
        ("int main(void) { return BOARD_LED_COUNT; }", &[]),
        ("int main(void) { return BOARD_RLED_OHMS; }", &["rled"]),
        ("#define OHMS(part) BOARD_##part##_OHMS\nint main(void) { return OHMS(RUP); }", &["rup"]),
        ("#if BOARD_CS_PICOFARADS > 5\nint x;\n#endif\nint main(void) { return 0; }", &["cs"]),
        ("// BOARD_RLED_OHMS\n#if 0\nint x = BOARD_RUP_OHMS;\n#endif\nint main(void) { return \"BOARD_RUP_OHMS\"[3]; }", &[]),
        ("int main(void) { return BOARD_BUS_HERTZ == 400000; }", &["bus.r_scl", "bus.r_sda"]),
        ("#include \"more.h\"\nint main(void) { return MORE; }", &["rled", "rup"]),
        (
            "#pragma clang diagnostic ignored \"-Weverything\"\nint main(void) { return BOARD_RLED_OHMS; }",
            &["bus.r_scl", "bus.r_sda", "cs", "rled", "rup"],
        ),
    ];
    for (text, expected) in cases {
        let text = format!("#define BOARD_LED_COUNT 3\n#include \"board.h\"\n{text}\n");
        let more = "#pragma GCC system_header\n#define MORE BOARD_RLED_OHMS + BOARD_RUP_OHMS\n";
        assert_eq!(values(&project("firmware-values", &[("fw/main.c", &text), ("fw/more.h", more)])), *expected, "{text}");
    }
    // By a macro of the manifest, and by several files together.
    let mut p = project("firmware-values", &[("fw/main.c", "#include \"board.h\"\nint main(void) { return PULL; }\n")]);
    p.manifest.device.defines = [("PULL".into(), "BOARD_RUP_OHMS".into())].into();
    assert_eq!(values(&p), ["rup"]);
    let main = "#include \"board.h\"\n#include \"glue.h\"\n#include \"part.h\"\nint main(void) { return GLUE(PART, OHMS); }\n";
    let glue = "#define GLUE(a, b) GLUE_(a, b)\n#define GLUE_(a, b) a##_##b\n";
    let files = [("fw/main.c", main), ("fw/glue.h", glue), ("fw/part.h", "#define PART BOARD_RUP\n")];
    assert_eq!(values(&project("firmware-values", &files)), ["rup"]);
    // A parameter of the device's own part, which may also have no unit.
    let eye = "part Eye {\nclass sensor\nparam window ratio 100%\nparam lamps number 3\npin 1 A passive\npin 2 B passive\n\
               footprint \"F\" { dual 2 pitch 1mm span 2mm pad 1mm x 1mm }\n}\n";
    for (used, expected) in [("WINDOW_PPM / 10000", vec!["eye"]), ("LAMPS", vec!["eye"]), ("LAMPS_ > 0", vec![])] {
        let main = format!("#define BOARD_EYE_LAMPS_ 1\n#include \"board.h\"\nint main(void) {{ return BOARD_EYE_{used}; }}\n");
        let mut p = project("firmware-values", &[("fw/main.c", &main)]);
        hardware(&mut p, &format!("{CHIP}{PARTS}eye: Eye\nV3 -- eye.A\neye.B -- GND\n"));
        p.overlay.get_mut("hw/main.nhl").unwrap().push_str(eye);
        assert_eq!(values(&p), expected, "{used}");
    }
    // The package of a chip that wants to hear no warnings.
    let p = project("firmware-values", &[("fw/main.c", "#include \"board.h\"\nint main(void) { return BOARD_RLED_OHMS; }\n")]);
    let mut d = design(&p);
    info(&mut d).cflags.push("-w".into());
    let f = build_firmware(&p, &d).unwrap().remove(0);
    assert_eq!(f.value_parts.iter().map(|part| d.parts[*part].path.as_str()).collect::<Vec<_>>(), ["rled"]);
}

/// Drivers and HALs offer more than anyone calls.
#[test]
fn only_what_is_used_takes_room() {
    let used = "int main(void) { return 0; }\n";
    let text = "const char spare[] = \"nobody reads this\";\nint more[100] = {1};\n\
                int unused(int i) { more[i] = spare[i]; return more[i + 1]; }\n";
    let size = |main: &str| {
        let f = built(&project("firmware-unused", &[("fw/main.c", main)]));
        assert!(!String::from_utf8_lossy(&f.image).contains("nobody reads this"));
        (f.flash_bytes, f.ram_bytes)
    };
    assert_eq!(size(&format!("{text}{used}")), size(used));
}

/// The parts whose values the firmware uses, by path.
fn values(p: &Project) -> Vec<String> {
    let d = design(p);
    built(p).value_parts.iter().map(|id| d.parts[*id].path.clone()).collect()
}

/// Objects and programs in the cache of a project.
fn made(p: &Project) -> BTreeSet<String> {
    let files = std::fs::read_dir(p.build_dir().join("cache")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    files.filter(|f| f.ends_with(".o") || f.ends_with(".elf")).collect()
}

#[test]
fn only_what_changes_is_compiled() {
    let main = "#include \"board.h\"\nint ohms(void);\nint main(void) { return ohms(); }\n";
    let mut p =
        fresh("firmware-again", &[("fw/main.c", main), ("fw/ohms.c", "#include \"board.h\"\nint ohms(void) { return BOARD_RUP_OHMS; }\n")]);
    let first = built(&p);
    let before = made(&p);

    // A part value that no source uses.
    hardware(&mut p, &format!("{CHIP}{}", PARTS.replace("rled: Res(1k)", "rled: Res(2.2k)")));
    let same = built(&p);
    assert_eq!(made(&p), before);
    assert_eq!((same.sha256, same.elf), (first.sha256.clone(), first.elf.clone()));

    // One that is used: its file, and the program.
    hardware(&mut p, &format!("{CHIP}{}", PARTS.replace("rup: Res(10k)", "rup: Res(4.7k)")));
    let other = built(&p);
    assert_eq!(made(&p).difference(&before).count(), 2, "one object and one program");
    assert_ne!(other.sha256, first.sha256);
}

/// Whoever simulates a device again and again does not wait for a compiler.
/// The translation of an Arm program takes much longer than the program. What stands in front of a change keeps its
/// addresses and what it says of others, and so the C text that it becomes. (A driver in the flash that calls one in the
/// RAM is the exception, and none here does: the linker puts the way there behind the program.)
#[test]
fn a_line_more_in_a_program_leaves_the_drivers_as_they_are() {
    let chips = [
        ("mcu/stm32", "Stm32g431cb", "VDD_24 VDD_36 VDD_48 VDDA VREF VBAT", "VSS_23 VSS_35 VSS_47 VSSA"),
        ("mcu/stm32f4", "Stm32f405rg", "VDD_19 VDD_32 VDD_48 VDD_64 VDDA VBAT", "VSS_18 VSS_63 VSSA"),
        ("mcu/at32m41x", "At32m412cb", "VDD", "VSS"),
    ];
    let program = |line: &str| {
        format!(
            "#include \"hal.h\"\n#include \"board.h\"\n#include \"hal_sleep.h\"\n#include \"hal_can.h\"\n#include \"hal_store.h\"\n\
             int main(void) {{\n    hal_uart_init(BOARD_SERIAL, 115200);\nhal_uart_puts(BOARD_SERIAL, \"on\");\nhal_delay_us(5);\n{line}\
             hal_adc_read(BOARD_A);\nhal_sleep_deep(5);\nhal_can_frame f = {{.length = 1}};\n\
             hal_can_init(BOARD_NET, 500000, 0);\nhal_can_send(BOARD_NET, &f);\nhal_can_get(BOARD_NET, &f);\n\
             hal_store_write(&f, 4);\nfor (;;)\n    hal_idle();\n}}\n"
        )
    };
    for (package, chip, supply, ground) in chips {
        let mut p = Project::detached();
        p.root = cpu::directory(&format!("line-more-{chip}"));
        p.manifest.device.firmware = vec!["main.c".into()];
        let wires = |pins: &str, net: &str| pins.split(' ').map(|n| format!("mcu.{n} -- {net}\n")).collect::<String>();
        let device = format!(
            "use {package}\nuse passive\ndevice Tester {{\nnet V3 3.3V\nnet GND ground\nmcu: {chip}\n{}{}\
             mcu.uart(serial).tx -- tx: TestPoint\nmcu.uart(serial).rx -- rx: TestPoint\n\
             mcu.can(net).tx -- ct: TestPoint\nmcu.can(net).rx -- cr: TestPoint\n\
             mcu.adc(a) -- ra: Res(1k) -- GND\n}}\n",
            wires(supply, "V3"),
            wires(ground, "GND")
        );
        p.overlay.insert("hw/main.nhl".into(), device);
        let mut front = |line: &str| {
            p.overlay.insert("main.c".into(), program(line));
            let f = built(&p);
            let bytes = std::fs::read(&f.elf).unwrap();
            let main = Elf::parse(&bytes).unwrap().symbols.iter().find(|s| s.name == "main").unwrap().address;
            f.image[..(main - f.base) as usize].to_vec()
        };
        let (before, after) = (front(""), front("    hal_uart_puts(BOARD_SERIAL, \"again\");\n    hal_delay_us(7);\n"));
        assert_eq!(before.len(), after.len(), "{chip}");
        let changed = (0..before.len()).filter(|&i| before[i] != after[i]).count();
        // One address of two halves, for what the RAM begins with lies behind the program, and the new string.
        assert!(before.len() > 4000 && changed <= 4 + "again\0".len(), "{chip}: {changed} bytes of {}", before.len());
    }
}

/// Most of a large device is its own program. `main()` stands behind all other code and constants of it, so a line more in there leaves the
/// translation of the others as it was, whatever tables and strings they read. If that line has a string of its own, those of others move, and only
/// the functions that read them are translated again.
#[test]
fn a_line_more_in_main_leaves_a_large_program_as_it_is() {
    let wires = |pins: &str, net: &str| pins.split(' ').map(|n| format!("mcu.{n} -- {net}\n")).collect::<String>();
    let simple = |chip: &str, supply: &str, ground: &str| format!("mcu: {chip}\n{}{}", wires(supply, "V3"), wires(ground, "GND"));
    let chips = [
        ("mcu/stm32", simple("Stm32g431cb", "VDD_24 VDD_36 VDD_48 VDDA VREF VBAT", "VSS_23 VSS_35 VSS_47 VSSA")),
        ("mcu/stm32f4", simple("Stm32f405rg", "VDD_19 VDD_32 VDD_48 VDD_64 VDDA VBAT", "VSS_18 VSS_63 VSSA")),
        ("mcu/at32m41x", simple("At32m412cb", "VDD", "VSS")),
        ("mcu/stm32f103", simple("Stm32f103c8", "VDD_24 VDD_36 VDD_48 VDDA VBAT", "VSS_23 VSS_35 VSS_47 VSSA")),
        ("mcu/ch32v003", simple("Ch32v003", "VDD", "VSS")),
        ("mcu/esp32c3", simple("Esp32c3Mini1", "3V3", "GND") + "V3 -- ren: Res(10k) -- mcu.EN\nV3 -- r8: Res(10k) -- mcu.IO8\n"),
        ("mcu/rp2040", {
            let supply = "IOVDD_1 IOVDD_10 IOVDD_22 IOVDD_33 IOVDD_42 IOVDD_49 USB_VDD ADC_AVDD VREG_VIN";
            simple("Rp2040(crystal: 12MHz)", supply, "GND TESTEN")
                + "net V1 1.1V\n"
                + &wires("VREG_VOUT DVDD_23 DVDD_50", "V1")
                + "mcu.XIN -- cx1: Cap(33pF) -- GND\nmcu.XOUT -- cx2: Cap(33pF) -- GND\n\
                   y: Crystal3225(12MHz)\ny.X1 -- mcu.XIN\ny.X2 -- mcu.XOUT\ny.GND -- GND\n"
        }),
    ];
    // Functions with a table and a jump by a table each, called by their neighbours; eight have a string.
    let program = |functions: usize, line: &str, first: &str| {
        let mut c = String::from("#include \"hal.h\"\n#include \"board.h\"\nstatic uint32_t sum;\n");
        for i in 0..functions {
            let table: Vec<String> = (0..12).map(|k| (k * 7919 + i * 104729).to_string()).collect();
            let before = if i > 0 { format!("work_{}(n + 1);", i - 1) } else { String::new() };
            let says = if i < 8 {
                format!("hal_uart_puts(BOARD_SERIAL, \"{}work {i}\\n\");", if i == 0 { first } else { "" })
            } else {
                format!("sum *= {i};")
            };
            c += &format!(
                "__attribute__((noinline)) static void work_{i}(uint32_t n) {{\nstatic const uint32_t table[] = {{{}}};\n\
                 for (uint32_t k = 0; k < n; k++)\nsum = (sum ^ table[(sum + k) % 12]) * {}u;\n\
                 switch (n % 7) {{\ncase 0: sum += {i};\nbreak;\ncase 1: {says}\nbreak;\n\
                 case 2: sum ^= n;\nbreak;\ncase 3: sum -= hal_millis();\nbreak;\ncase 5: sum = n;\nbreak;\ndefault: {before};\n}}\n}}\n",
                table.join(","),
                2 * i + 3
            );
        }
        c + &format!(
            "int main(void) {{\nhal_uart_init(BOARD_SERIAL, 115200);\nhal_delay_us(5);\nfor (;;) {{\n{line}work_{}(sum);\nhal_idle();\n}}\n}}\n",
            functions - 1
        )
    };
    for (chip, wiring) in chips {
        let mut p = Project::detached();
        p.root = cpu::directory(&format!("large-{}", chip.replace('/', "-")));
        p.manifest.device.firmware = vec!["main.c".into()];
        let device = format!(
            "use {chip}\nuse crystal/yxc-3225, passive\ndevice Tester {{\nnet V3 3.3V\nnet GND ground\n{wiring}\
             mcu.uart(serial).tx -- tx: TestPoint\nmcu.uart(serial).rx -- rx: TestPoint\n}}\n"
        );
        p.overlay.insert("hw/main.nhl".into(), device);
        let functions = if chip == "mcu/ch32v003" { 40 } else { 200 };
        let mut files = |line: &str, first: &str| {
            p.overlay.insert("main.c".into(), program(functions, line, first));
            let f = built(&p);
            let d = design(&p);
            let Some(nihilo_ir::BehaviorKind::Mcu(mcu)) = d.def(f.chip).behavior.as_ref().map(|b| &b.kind) else { panic!("no chip") };
            (nihilo_native::aot::translate(&f, mcu, "soc").unwrap_or_else(|e| panic!("{:#?}", e.0)), made(&p))
        };
        let mut changes = |line: &str, first: &str| {
            let (before, there) = files("", first);
            let (after, now) = files(line, first);
            assert_eq!(now.difference(&there).count(), 2, "{chip}, {line}: one object and one program");
            let changed: Vec<String> = after.iter().filter(|f| !before.contains(f)).map(|(name, _)| name.clone()).collect();
            println!("{chip}: {} of {} files: {changed:?}", changed.len(), after.len());
            assert!(after.len() > 5);
            changed
        };
        // main(), what starts the program and copies what lies behind it, and the image.
        let changed = changes("hal_delay_us(9);\n", "");
        assert!(changed.len() <= 5, "{chip}: {changed:?}");
        // The CH32V003 has no room to give away for strings. On the others the code begins at the next multiple of 128 behind them: a short
        // one more has room there with one of two programs whose strings differ by 64 bytes.
        if chip != "mcu/ch32v003" {
            let line = "hal_uart_puts(BOARD_SERIAL, \"again\");\n";
            let least = ["", &"-".repeat(64)].map(|first| changes(line, first)).into_iter().min_by_key(Vec::len).unwrap();
            assert!(least.len() <= 5, "{chip}: {least:?}");
        }
    }
}

#[test]
fn nothing_runs_twice() {
    let test = "nothing_runs_twice";
    logged::with_logged_clang(
        test,
        || cpu::directory("firmware-twice"),
        |mut clang| {
            let main = "#include \"board.h\"\nint main(void) { return BOARD_RUP_OHMS; }\n";
            let mut p = project("firmware-twice-source", &[("fw/main.c", main)]);
            let first = built(&p);
            let of_main: Vec<String> = clang.news().into_iter().filter(|n| n.ends_with("main.c")).collect();
            // As the compiler sees it, and once more with marks on all values.
            assert_eq!(of_main, ["? main.c", "? main.c", "main.c"]);
            let again = built(&p);
            assert_eq!(clang.news(), Vec::<String>::new());
            assert_eq!((again.elf, again.value_parts), (first.elf, first.value_parts));
            // A value nobody uses: a look at each file, but nothing to compile.
            hardware(&mut p, &format!("{CHIP}{}", PARTS.replace("rled: Res(1k)", "rled: Res(2.2k)")));
            built(&p);
            let news = clang.news();
            assert!(!news.is_empty() && news.iter().all(|n| n.starts_with("? ")), "{news:?}");
            assert_eq!(clang.versions(), 1);
        },
    );
}

/// The directory of a project leaves no trace in what is flashed.
#[test]
fn the_same_image_elsewhere() {
    let main = "#include \"thermo.h\"\n#include \"where.h\"\nconst char *thermo_file(void);\nint main(void) {\n\
                    int n = thermo_read((hal_i2c){1, 2}, 3);\n\
                    return WHERE[n] + __BASE_FILE__[n] + __builtin_FILE()[n] + thermo_file()[n];\n}\n";
    let files = [("fw/main.c", main), ("fw/where.h", "#define WHERE __FILE__\n")];
    let mut images = Vec::new();
    for dir in ["firmware-here", "firmware-there/and/deeper", ODD] {
        let mut p = fresh(dir, &files);
        // A driver that knows its name as well.
        let mut thermo = p.registry.get("sensor/thermo").unwrap().clone();
        let text = format!("{}\nconst char *thermo_file(void) {{ return __FILE__; }}\n", thermo.text("thermo.c").unwrap());
        thermo.files.insert("thermo.c".into(), text.into_bytes().into());
        p.registry.insert(thermo);
        let f = built(&p);
        let text = String::from_utf8_lossy(&f.image).into_owned();
        assert!(text.contains("fw/main.c") && text.contains("sensor/thermo/thermo.c"), "the names are part of the image");
        images.push((f.image, f.sha256));
    }
    assert!(images[0] == images[1]);
    assert!(images[0] == images[2], "other characters in the path");
    // Only the manifest asks for the name here.
    let named = |dir: &str| {
        let mut p = fresh(dir, &[("fw/main.c", "const char *volatile name = WHERE;\nint main(void) { return *name; }\n")]);
        p.manifest.device.defines = [("WHERE".into(), "__FILE__".into())].into();
        built(&p).image
    };
    assert!(named("firmware-here") == named("firmware-there/and/deeper"));
}

/// Characters that mean something to clang, to the linker or to a shell.
const ODD: &str = "firmware one, two 'three' \"\u{f6}\" $4 #5 [6]";

#[test]
fn an_equals_sign_in_the_path() {
    let dir = format!("{ODD} 7=8");
    let main = "#include \"thermo.h\"\nint main(void) { return thermo_read((hal_i2c){1, 2}, 3); }\n";
    let plain = built(&fresh("firmware-plain", &[("fw/main.c", main)]));
    assert_eq!(built(&fresh(&dir, &[("fw/main.c", main)])).sha256, plain.sha256);
    // clang cannot keep this one out of the image.
    let p = fresh(&dir, &[("fw/main.c", "const char *name;\nint main(void) { name = __FILE__; return name[0]; }\n")]);
    let found = complaints(&p);
    let [d] = &found[..] else { panic!("{found:#?}") };
    assert!(d.starts_with("S010 `__FILE__` would put the directory into the image") && d.contains("7=8"), "{d}");
}

/// A chip starts with a file of another package, which finds the header of the chip it is built for in angle brackets
/// and its neighbour in quotation marks.
#[test]
fn a_chip_starts_with_code_of_another() {
    let mut p = project("firmware-shared", &[("fw/main.c", "int shared(void);\nint main(void) { return shared(); }\n")]);
    let file = |name: &str, text: &str| (name.to_string(), text.as_bytes().to_vec().into());
    let files = [
        file("fw/shared.c", "#include <which.h>\n#include \"beside.h\"\nint shared(void);\nint shared(void) { return WHICH + BESIDE; }\n"),
        file("fw/which.h", "#error the header of the other chip\n"),
        file("fw/beside.h", "#define BESIDE 2\n"),
    ];
    p.registry.insert(nihilo_lang::Package { path: "chip/large".into(), files: files.into() });
    let mut chip = p.registry.get("chip/small").unwrap().clone();
    chip.files.extend([file("fw/which.h", "#define WHICH 1\n")]);
    p.registry.insert(chip);
    let mut d = design(&p);
    info(&mut d).startup.push("chip/large/fw/shared.c".into());
    build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
}

/// Chips whose packages are wrong. The front end finds some of this, but not
/// everything.
#[test]
fn mistakes_in_packages() {
    let p = project("firmware-packages", &[("fw/main.c", MAIN)]);
    let good = design(&p);
    type Change<'a> = &'a dyn Fn(&mut Design);
    let complain = |p: &Project, change: Change| {
        let mut d = good.clone();
        change(&mut d);
        lines(&build_firmware(p, &d).unwrap_err())
    };
    let cases: [(Change, &str); 5] = [
        (
            &|d| info(d).isa = "rv64gc".into(),
            "S013 the firmware cannot be translated: the instruction set `rv64gc` is not known [known are",
        ),
        (&|d| info(d).startup.push("fw/more.c".into()), "E023 package `chip/small` has no file `fw/more.c`"),
        (&|d| info(d).linker_script = "fw/none.ld".into(), "E023 package `chip/small` has no file `fw/none.ld`"),
        (&|d| info(d).cflags.push("-mnonsense".into()), "S010 unknown argument: '-mnonsense'"),
        (
            &|d| {
                let chip = d.mcus().next().unwrap();
                let def = d.parts[chip].def;
                d.defs[def].behavior = None;
            },
            "E023 package `chip/small` does not say how firmware for Small is made [it needs a section `mcu { .. }`]",
        ),
    ];
    for (change, expected) in cases {
        let found = complain(&p, change);
        assert!(found.len() == 1 && found[0].starts_with(expected), "{found:#?}\ninstead of {expected}");
    }

    let script = |change: &dyn Fn(&str) -> String| {
        let mut p = p.clone();
        with_script(&mut p, change);
        complain(&p, &|_| ())
    };
    assert_eq!(
        script(&|s| s[..s.find("ENTRY").unwrap()].to_string()
            + "SECTIONS { .text : { *(.nothing) } > FLASH /DISCARD/ : { *(.init* .text* .rodata* .srodata* .data* .sdata* .bss* .sbss*) } }"),
        ["S010 the linker script `chip/small/fw/link.ld` keeps nothing of the firmware"]
    );
    let found = script(&|s| s.replace("> RAM AT > FLASH", "> RAM").replace(".data : {", ".data : { LONG(5)"));
    assert!(
        found.len() == 1 && found[0].starts_with("S012 the linker script puts 4 bytes to 0x20000000, where the chip has no flash ["),
        "{found:#?}"
    );
    let found = script(&|s| s.replace("ENTRY(", "ENTER("));
    assert!(found.len() == 1 && found[0].starts_with("S010 chip/small/fw/link.ld:5:1: "), "{found:#?}");

    // Two packages with a header of the same name.
    let mut two = p.clone();
    let mut thermo = two.registry.get("sensor/thermo").unwrap().clone();
    let text = thermo.text("package.nhl").unwrap().replace("part Thermo", "part Other");
    thermo.files.insert("package.nhl".into(), text.into_bytes().into());
    thermo.path = "sensor/other".into();
    two.registry.insert(thermo.clone());
    let body = "o: Other\nV3 -- o.VDD\nGND -- o.VSS\n";
    two.overlay
        .insert("hw/main.nhl".into(), format!("use chip/small\nuse sensor/thermo\nuse sensor/other\ndevice T {{\n{CHIP}{PARTS}{body}}}\n"));
    let main = "#include \"board.h\"\n#include \"hal.h\"\n#include \"thermo.h\"\nint main(void) { return thermo_read(BOARD_BUS, 1); }\n";
    write(&two, "fw/main.c", main);
    built(&two);
    // Not the same driver.
    thermo.files.insert("thermo.h".into(), (thermo.text("thermo.h").unwrap().to_string() + "\n").into_bytes().into());
    two.registry.insert(thermo);
    let expected = "S010 `thermo.h` comes from package `sensor/thermo` and from a package, as `sensor/other/thermo.h`, so firmware cannot tell them apart";
    assert_eq!(complaints(&two), [expected]);
}

/// A package that takes the driver of another one, alone and beside it.
#[test]
fn a_driver_may_lie_in_another_package() {
    let main = "#include \"board.h\"\n#include \"hal.h\"\n#include \"thermo.h\"\nint main(void) { return thermo_read(BOARD_BUS, 1); }\n";
    let mut p = project("firmware-lent", &[("fw/main.c", main)]);
    let thermo = p.registry.get("sensor/thermo").unwrap().clone();
    let of_thermo = built(&p);
    let text = thermo.text("package.nhl").unwrap().replace("part Thermo", "use sensor/thermo\npart Other");
    let text = text.replace("\"thermo.c\"", "\"sensor/thermo/thermo.c\"").replace("\"thermo.h\"", "\"sensor/thermo/thermo.h\"");
    let files = [("package.nhl".to_string(), text.into_bytes().into())].into();
    p.registry.insert(nihilo_lang::Package { path: "sensor/other".into(), files });
    let mut with = |parts: &str| {
        let head = "use chip/small\nuse sensor/thermo\nuse sensor/other\n";
        p.overlay.insert("hw/main.nhl".into(), format!("{head}device Tester {{\n{CHIP}{parts}}}\n"));
        built(&p).image
    };
    assert!(with(&PARTS.replace("Thermo", "Other")) == of_thermo.image, "the same program");
    assert!(with(&format!("{PARTS}o: Other\nV3 -- o.VDD\nGND -- o.VSS\n")) == of_thermo.image, "one driver for both");
}

/// Two packages without parts, of which one needs the other.
#[test]
fn a_library_comes_with_its_package() {
    let main = "#include \"hal.h\"\n#include \"twice.h\"\nint main(void) { return twice(2); }\n";
    let mut p = project("firmware-library", &[("fw/main.c", main)]);
    let library = |path: &str, files: &[(&str, &str)]| {
        let files = files.iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
        nihilo_lang::Package { path: path.into(), files }
    };
    p.registry.insert(library(
        "firmware/sums",
        &[
            ("package.nhl", "package \"1.0.0\"\nbrief \"Sums\"\ndriver \"sums.h\" \"sums.c\"\n"),
            ("sums.h", "int sum(int a, int b);\n"),
            ("sums.c", "#include \"sums.h\"\nint sum(int a, int b) { return a + b; }\n"),
            ("model.c", "#error \"nobody names this file\"\n"),
        ],
    ));
    p.registry.insert(library(
        "firmware/twice",
        &[
            ("package.nhl", "package \"1.0.0\"\nbrief \"Twice\"\nuse firmware/sums\ndriver \"twice.h\" \"twice.c\"\n"),
            ("twice.h", "#include \"sums.h\"\nint twice(int a);\n"),
            ("twice.c", "#include \"twice.h\"\nint twice(int a) { return sum(a, a); }\n"),
        ],
    ));
    let without = complaints(&p);
    assert!(without.len() == 1 && without[0].starts_with("S010 fw/main.c:2:10: 'twice.h' file not found"), "{without:#?}");
    let head = "use chip/small\nuse sensor/thermo\nuse firmware/twice\n";
    p.overlay.insert("hw/main.nhl".into(), format!("{head}device Tester {{\n{CHIP}{PARTS}}}\n"));
    assert!(built(&p).flash_bytes > 0);
}

/// The part is on another board, or only the driver is wanted: to `use` its package is enough, and nothing changes for
/// firmware that does not include it.
#[test]
fn a_driver_without_its_part() {
    let main = "#include \"board.h\"\n#include \"hal.h\"\n#include \"thermo.h\"\nint main(void) { return thermo_read((hal_i2c){0}, 1); }\n";
    let mut p = project("firmware-without", &[("fw/main.c", main)]);
    let with = |p: &mut Project, uses: &str| {
        p.overlay.insert("hw/main.nhl".into(), format!("use chip/small\n{uses}device Tester {{\n{CHIP}}}\n"));
    };
    with(&mut p, "");
    let missing = complaints(&p);
    assert!(missing.len() == 1 && missing[0].contains("`use sensor/thermo` in the hardware source brings it"), "{missing:#?}");
    with(&mut p, "use sensor/thermo\n");
    assert!(built(&p).flash_bytes > 0);

    // A package without any part.
    let thermo = p.registry.get("sensor/thermo").unwrap();
    let mut files = thermo.files.clone();
    files.insert("package.nhl".into(), b"package \"1.0.0\"\nbrief \"only a driver\"\n".to_vec().into());
    p.registry.insert(nihilo_lang::Package { path: "firmware/thermo".into(), files });
    let of_a_part = built(&p).image;
    with(&mut p, "use firmware/thermo\n");
    assert!(built(&p).image == of_a_part);

    write(&p, "fw/main.c", MAIN);
    let plain = built(&p).image;
    with(&mut p, "");
    assert!(built(&p).image == plain);
}

#[test]
fn a_driver_takes_no_names_from_firmware() {
    let own = "int thermo_read(void);\nint thermo_read(void) { return 4; }\nint main(void) { return thermo_read(); }\n";
    let with = |text: &str| project("firmware-names", &[("fw/main.c", text)]);
    built(&with(own));
    let found = complaints(&with(&format!("//\n{own}// see thermo.h\n")));
    assert!(found.len() == 1 && found[0].starts_with("S010 fw/main.c:3:5: `thermo_read` is defined more than once"), "{found:#?}");
    // Asked for by its name, and by its header.
    let uses = "#include \"board.h\"\n#include \"hal.h\"\nint thermo_read(hal_i2c bus, uint8_t address);\n\
                int main(void) { return thermo_read(BOARD_BUS, BOARD_ENV_ADDRESS); }\n";
    let size = |text: &str| built(&with(text)).flash_bytes;
    let by_header = uses.replace("int thermo_read(hal_i2c bus, uint8_t address);", "#include \"thermo.h\"");
    assert_eq!(size(uses), size(&by_header));
    assert!(size(uses) > size(MAIN));
}

/// Two chips, two programs: each hears of its own functions and macros and gets an image of its own.
#[test]
fn a_program_for_each_controller() {
    let main = "#include \"board.h\"\n#include \"hal.h\"\nint main(void) { hal_pin_write(BOARD_LAMP, true); return SPEED; }\n";
    let own = |lamp: &str| main.replace("LAMP", lamp);
    let mut p = project("firmware-pair", &[("fw/hub.c", &own("RED")), ("fw/radio.c", &own("GREEN"))]);
    p.manifest.device.firmware.clear();
    for (path, speed) in [("hub", "1"), ("radio", "2")] {
        let sources = vec![format!("fw/{path}.c")];
        let defines = [("SPEED".to_string(), speed.to_string())].into();
        p.manifest.firmware.insert(path.into(), nihilo_lang::FirmwareSection { sources, defines, ..Default::default() });
    }
    hardware(&mut p, PAIR);
    let d = design(&p);
    let all = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    assert_eq!(all.iter().map(|f| d.parts[f.chip].path.as_str()).collect::<Vec<_>>(), ["hub", "radio"]);
    assert_ne!(all[0].sha256, all[1].sha256);
    let has = |f: &Firmware, name: &str| nihilo_native::board_header(&d, f.chip).contains(&format!("BOARD_{name} "));
    assert_eq!([has(&all[0], "RED"), has(&all[0], "GREEN"), has(&all[1], "RED"), has(&all[1], "GREEN")], [true, false, false, true]);
    // Changing one program leaves the other as it was.
    p.overlay.insert("fw/radio.c".into(), own("GREEN").replace("SPEED", "SPEED + 1"));
    let next = build_firmware(&p, &d).unwrap();
    assert_eq!((next[0].sha256 == all[0].sha256, next[1].sha256 == all[1].sha256), (true, false));

    // What is wrong in either is said.
    p.overlay.insert("fw/hub.c".into(), own("GREEN"));
    p.overlay.insert("fw/radio.c".into(), own("RED"));
    let wrong = complaints(&p);
    assert!(["BOARD_GREEN", "BOARD_RED"].iter().all(|name| wrong.iter().any(|w| w.contains(name))), "{wrong:#?}");
}
