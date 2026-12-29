//! Programs for this computer, and what stands in for the C library on Windows.

mod fake;

use nihilo_ir::BehaviorKind;
use nihilo_lang::Project;
use nihilo_native::build::build_for;
use nihilo_native::cc::{Cc, Key};
use nihilo_native::{Host, build_firmware};
use std::collections::BTreeSet;
use std::io::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Whatever goes wrong is its exit code. The numbers are those of C11, or follow from it.
const PROGRAM: &str = r#"
#include <assert.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

/* As on Linux: Microsoft's rules would cut the first to 32 bits and give each field a place of its own. */
enum { LONG = 20000000000 };
struct fields {
    uint8_t a : 4;
    uint16_t b : 12;
};
_Static_assert(LONG / 10 == 2000000000 && sizeof(struct fields) == 2, "C as on Linux");

static int larger(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}

/* More than a page of stack, each of it touched. */
static __attribute__((noinline)) int deep(volatile int n) {
    volatile char room[100000];
    for (int i = 0; i < 100000; i += 1000)
        room[i] = (char)(i / 1000 + n);
    return room[99000];
}

/* Nothing is handed to it: `mainCRTStartup` of rt/windows/base.c calls it like that. */
int main(void) {
    static_assert(sizeof(int) == 4, "C11 7.2 has this in assert.h");
    volatile uint64_t big = 0x123456789abcdefu, small = 1000003;
    assert(big > small);
    unsigned __int128 wide = (unsigned __int128)big * 0xfedcba987654321u;
    if ((uint64_t)(wide / 0xfedcba987654321u) != big || wide % 0xfedcba987654321u)
        return 1;
    /* Neither half of the divisor is empty. */
    unsigned __int128 divisor = ((unsigned __int128)small << 64) | 5;
    if ((uint64_t)((divisor * 77 + 3) / divisor) != 77 || (uint64_t)((divisor * 77 + 3) % divisor) != 3)
        return 2;
    char text[80];
    if (snprintf(text, 8, "%s", "0123456789") != 10 || strcmp(text, "0123456"))
        return 3;
    snprintf(text, sizeof text, "%.17g %zu %llu %e", 0.1, sizeof text, (unsigned long long)big, 1e-5);
    if (strcmp(text, "0.10000000000000001 80 81985529216486895 1.000000e-05"))
        return 4;
    char *block = aligned_alloc(64, 128);
    if ((uintptr_t)block % 64)
        return 5;
    strcpy(block, "kept");
    block = realloc(block, 100000);
    if (strcmp(block, "kept"))
        return 6;
    free(block);
    int *zeros = calloc(1000, sizeof *zeros);
    for (int i = 0; i < 1000; i++)
        if (zeros[i])
            return 7;
    free(zeros);
    int numbers[] = {3, 1, 2};
    qsort(numbers, 3, sizeof *numbers, larger);
    if (numbers[0] != 1 || numbers[2] != 3)
        return 8;
    if (lrint(2.5) != 2 || lround(2.5) != 3 || hypot(3, 4) != 5 || !isfinite(sqrt(2)) || !isnan(NAN))
        return 9;
    if (deep(1) != 100)
        return 10;
    int year;
    char month[4];
    if (sscanf("in 2026 Dec", "in %d %3s", &year, month) != 2 || year != 2026 || strcmp(month, "Dec"))
        return 11;
    /* Later than the day on which this was written. */
    struct timespec now = {0};
    if (timespec_get(&now, TIME_UTC) != TIME_UTC || now.tv_sec < 1798329600 || now.tv_nsec < 0 || now.tv_nsec > 999999999)
        return 12;
    fprintf(stderr, "said\n");
    return 0;
}
"#;

fn links_for_windows() -> bool {
    // The one that belongs to clang, which need not be on the path.
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let linker = Command::new(&clang).arg("-print-prog-name=lld-link").output().unwrap();
    let linker = String::from_utf8(linker.stdout).unwrap();
    let there = Command::new(linker.trim()).arg("--version").output().is_ok_and(|o| o.status.success());
    if !there {
        eprintln!("skipped: lld-link is not installed");
    }
    there
}

fn built(host: Host, test: &str) -> Option<PathBuf> {
    if host != Host::here() && !links_for_windows() {
        return None;
    }
    let cache = std::env::temp_dir().join(format!("nihilo-host-{test}-{}", std::process::id()));
    let cc = Cc::new(&cache).unwrap();
    let dir = cc.directory([("main.c", PROGRAM)]).unwrap();
    let main = cc.object(&dir.join("main.c"), &host.flags(&cc).unwrap(), Key::Path).unwrap();
    assert!(main.warnings.0.is_empty(), "{:?}", main.warnings);
    Some(host.link(&cc, &[main.path]).unwrap())
}

#[test]
fn a_program_for_this_computer() {
    let exe = built(Host::here(), "here").unwrap();
    let out = Command::new(&exe).output().unwrap();
    assert_eq!((out.status.code(), &*String::from_utf8_lossy(&out.stderr).replace('\r', "")), (Some(0), "said\n"));
    std::fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}

/// Windows says 5 or 32 while a scanner looks at a new file; that passes, or somebody has to hear of it.
#[test]
fn what_a_scanner_holds() {
    let tries = |host: Host, code: i32, held: u32| {
        let mut count = 0;
        let done = host.patiently(|| {
            count += 1;
            if count > held { Ok(()) } else { Err(Error::from_raw_os_error(code)) }
        });
        (done.map_err(|e| e.raw_os_error().unwrap()), count)
    };
    assert_eq!(tries(Host::Windows, 5, 3), (Ok(()), 4));
    assert_eq!(tries(Host::Windows, 32, 1), (Ok(()), 2));
    assert_eq!(tries(Host::Windows, 5, 1000), (Err(5), 8));
    // A file that is not there does not come by waiting, and other systems mean what they say.
    assert_eq!(tries(Host::Windows, 2, 1), (Err(2), 1));
    assert_eq!(tries(Host::Linux, 5, 1), (Err(5), 1));
}

/// Until its input ends.
const WAITS: &str = "#include <stdio.h>
#ifdef _WIN32
#define stdin nh_binary(0)
#endif
int main(void) { char c; return (int)fread(&c, 1, 1, stdin); }
";

/// Two programs may come to the same result at the same time, and one of them runs already.
#[test]
fn a_program_that_runs_is_made_again() {
    let cache = std::env::temp_dir().join(format!("nihilo-host-again-{}", std::process::id()));
    let cc = Cc::new(&cache).unwrap();
    let dir = cc.directory([("main.c", WAITS)]).unwrap();
    let main = cc.object(&dir.join("main.c"), &Host::here().flags(&cc).unwrap(), Key::Path).unwrap().path;
    let make = || Host::here().link(&cc, std::slice::from_ref(&main)).unwrap();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let mut child = Command::new(make()).stdin(Stdio::piped()).spawn().unwrap();
                make();
                drop(child.stdin.take());
                assert!(child.wait().unwrap().success());
            });
        }
    });
    std::fs::remove_dir_all(&cache).unwrap();
}

/// Clang and lld are all it takes, on any system.
#[test]
fn a_program_for_windows() {
    let Some(exe) = built(Host::Windows, "windows") else { return };
    let bytes = std::fs::read(&exe).unwrap();
    assert_eq!(&bytes[..2], b"MZ");
    let named = |dll: &[u8]| bytes.windows(dll.len()).any(|w| w.eq_ignore_ascii_case(dll));
    assert!(named(b"ucrtbase.dll") && !named(b"vcruntime") && !named(b"msvcrt"));
    std::fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}

/// The only core that no package has a device of its own for.
const SMALLEST: [&str; 3] = [
    "[device]\nname = \"smallest\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n",
    "use mcu/stm32
use passive
device Smallest {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32g031g8
    mcu.VDD -- V3V3 -- near: Cap(100nF) -- GND
    mcu.VSS -- GND
}
",
    "#include \"hal.h\"\nint main(void) {\n    for (;;)\n        hal_idle();\n}\n",
];

/// What the instructions of a chip become takes other functions of the library than the models do.
#[test]
fn firmware_of_every_core_for_windows() {
    if !links_for_windows() {
        return;
    }
    let cache = std::env::temp_dir().join(format!("nihilo-host-cores-{}", std::process::id()));
    let cc = Cc::new(&cache).unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    let mut seen = BTreeSet::new();
    let shown = |e: nihilo_ir::Diags| -> String { e.0.iter().map(|d| format!("{} {}\n", d.code, d.message)).collect() };
    let smallest = fake::own_file("smallest");
    std::fs::create_dir_all(&smallest).unwrap();
    std::fs::write(smallest.join("nihilo.toml"), SMALLEST[0]).unwrap();
    std::fs::write(smallest.join("main.nhl"), SMALLEST[1]).unwrap();
    std::fs::write(smallest.join("main.c"), SMALLEST[2]).unwrap();
    let devices = [
        "mcu/esp32c3/test",
        "mcu/rp2040/test",
        "mcu/rp2350/test",
        "mcu/stm32/test",
        "mcu/stm32f4/test",
        "mcu/stm32f103/test",
        "../examples/sentinel",
        smallest.to_str().unwrap(),
    ];
    for device in devices {
        let p = Project::load(&registry.join(device)).unwrap_or_else(|e| panic!("{device}: {}", shown(e)));
        let d = nihilo_lang::compile(&p).design.unwrap();
        let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{device}: {}", shown(e)));
        let exe = build_for(Host::Windows, &cc, &p, &d, &firmware).unwrap_or_else(|e| panic!("{device}: {}", shown(e)));
        assert_eq!(&std::fs::read(exe).unwrap()[..2], b"MZ");
        for f in &firmware {
            let Some(BehaviorKind::Mcu(chip)) = d.def(f.chip).behavior.as_ref().map(|b| &b.kind) else { panic!("{device}") };
            seen.insert(chip.isa.clone());
        }
    }
    let every: BTreeSet<String> = std::fs::read_dir(registry.join("mcu"))
        .unwrap()
        .flat_map(|dir| {
            let text = std::fs::read_to_string(dir.unwrap().path().join("package.nhl")).unwrap();
            text.lines().filter_map(|l| l.trim().strip_prefix("isa ")).map(String::from).collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(seen, every);
    std::fs::remove_dir_all(&cache).unwrap();
}

/// `long` has 64 bits on Linux and macOS and 32 on Windows: a number that fits here would be another one there.
#[test]
fn no_long_in_models() {
    let mut todo: Vec<PathBuf> =
        ["../../registry", "rt", "../nihilo-motion/c"].map(|d| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(d)).into();
    let (mut seen, mut wrong) = (0, Vec::new());
    while let Some(at) = todo.pop() {
        if at.is_dir() {
            // What the library of Windows says of itself, and what tests have built. The library that a page brings with it is compiled
            // for wasm32 alone, where `long` has 32 bits, and has to have `strtol` and `lround`. `page.c` and `tones.c` keep the rule.
            let skip = at.ends_with("rt/windows") || at.ends_with("build") || at.ends_with("rt/web/musl");
            todo.extend(std::fs::read_dir(&at).unwrap().map(|e| e.unwrap().path()).filter(|_| !skip));
        } else if at.extension().is_some_and(|e| e == "c" || e == "h") && !at.ends_with("rt/web/base.c") {
            seen += 1;
            let text = std::fs::read_to_string(&at).unwrap();
            wrong.extend(with_long(&text).map(|line| format!("{}:{line}", at.display())));
        }
    }
    assert!(seen > 200, "only {seen} files");
    assert!(wrong.is_empty(), "int64_t, long long or strtoll():\n{}", wrong.join("\n"));
}

/// Lines of C that use it, in code and in formats.
fn with_long(text: &str) -> impl Iterator<Item = usize> {
    let mut comment = false;
    let code = |line: &str| {
        let mut out = String::new();
        let mut rest = line;
        while !rest.is_empty() {
            let (end, inside) = if comment { ("*/", true) } else { ("/*", false) };
            let (part, after) = rest.split_once(end).map_or((rest, None), |(a, b)| (a, Some(b)));
            if !inside {
                out += part;
            }
            comment = if after.is_some() { !comment } else { comment };
            rest = after.unwrap_or("");
        }
        let out = out.split("//").next().unwrap_or("").replace("long long", "").replace("long double", "");
        let quoted: Vec<&str> = out.split('"').collect();
        let word =
            |s: &&str| s.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| ["long", "strtol", "strtoul", "atol"].contains(&w));
        // `%ld`, `%06lx`, but not `%lld` or `%lf`.
        let format = |s: &&str| {
            s.split('%').skip(1).any(|f| {
                let f = f.trim_start_matches(|c: char| c.is_ascii_digit() || " .-+*#".contains(c));
                f.strip_prefix('l').is_some_and(|f| f.starts_with(['d', 'i', 'u', 'x', 'X']))
            })
        };
        quoted.iter().step_by(2).any(word) || quoted.iter().skip(1).step_by(2).any(format)
    };
    let found: Vec<bool> = text.lines().map(code).collect();
    found.into_iter().enumerate().filter(|(_, f)| *f).map(|(i, _)| i + 1)
}

#[test]
fn long_is_found() {
    let text =
        "long a;\nlong long b; // long\n/* a long\n long */ unsigned long c;\nsay(\"too long\");\nsay(\"%06lx %d\");\nsay(\"%lld\");";
    assert_eq!(with_long(text).collect::<Vec<_>>(), [1, 4, 6]);
}
