//! What is compiled again when something changes, and what is not.

mod fake;
mod logged;

use logged::with_logged_clang;
use nihilo_native::build::{Pieces, assemble};
use nihilo_native::{Image, RunOptions, run_scenario};
use std::path::{Path, PathBuf};
use std::time::Instant;

const DEVICE: &str = r#"
use test/chip, test/terminal, test/button, passive, world/bench-supply
device Bench {
    net VDD 5V
    net GND ground
    net TAP
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    chip.P0 -- led: Res(1k) -- GND
    VDD -- top: Res(1k) -- TAP -- low: Res(10k) -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- chip.P2
        term.TX -- chip.P3
    }
}
scenario run for 5ms { expect volts VDD 5V..5V from 1ms }
"#;

/// Edges in 5 ms: 10 us to start, then four in every turn of 51.875 us.
const BLINKS: u64 = 4 * 97;

/// An empty directory.
fn fresh(name: &str) -> PathBuf {
    let dir = fake::own_file(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What the image makes of the design: volts between the two resistors, where the
/// smaller one wins with the circuit of tests/fake, and edges at the LED.
fn try_out(source: &str, image: &Image) -> (f64, u64) {
    let d = fake::compile(&fake::project(source));
    let mut s = fake::start(image, &d, &d.scenarios[0]);
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    assert!(r.passed);
    let net = |part: &str| d.parts[d.part_by_path(part).unwrap()].pins[0].unwrap();
    (s.volts(0, net("low")).unwrap(), r.nodes[0].nets[net("led")].edges)
}

#[test]
fn only_what_changed_is_compiled() {
    let test = "only_what_changed_is_compiled";
    with_logged_clang(
        test,
        || fresh(test),
        |mut clang| {
            let blink = || Some(fake::program("blink", &[]));
            let everything = [
                "core.c",
                "cpu.c",
                "nh_cortex.c",
                "bus.c",
                "story.c",
                "eye.c",
                "tape.c",
                "serve.c",
                "host.c",
                "circuit.c",
                "board.c",
                "wires.c",
                "talk.c",
                "shaft.c",
                "nh_bodies.c",
                "nh_math.c",
                "native.c",
            ];
            let of_parts = ["chip.c", "terminal.c", "program.c", "? firmware.c", "firmware.c", "link"];
            let mut all: Vec<&str> = everything.into_iter().chain(of_parts).collect();
            all.sort();
            let (d, first) = fake::bench(DEVICE, blink());
            assert_eq!(clang.news(), all);
            assert_eq!(fake::bench(DEVICE, blink()).1.hash, first.hash);
            assert_eq!(clang.news(), Vec::<String>::new());

            // Values are data: they take no compiler, but the device behaves according to
            // them.
            let others = DEVICE.replace("Res(10k)", "Res(220ohm)").replace("term: Terminal", "term: Terminal(9600baud)");
            let (changed, image) = fake::bench(&others, blink());
            assert_eq!((clang.news(), &image.hash), (vec![], &first.hash));
            assert_ne!(d.parts, changed.parts);
            assert_eq!((try_out(DEVICE, &first), try_out(&others, &first)), ((5.0, BLINKS), (0.0, BLINKS)));

            // Another net: the tables and the circuit.
            let start = Instant::now();
            let moved = DEVICE.replace("chip.P0 -- led", "chip.P5 -- led");
            let (_, image) = fake::bench(&moved, blink());
            println!("a moved wire: {:?}", start.elapsed());
            assert_eq!(clang.news(), ["board.c", "link", "wires.c"]);
            assert_eq!(try_out(&moved, &image), (5.0, 0));

            // A part more of a kind that is there: nothing about models.
            let more = DEVICE.replace("harness {", "chip.P1 -- key: Button -- GND\n    harness {");
            fake::bench(&more, blink());
            assert_eq!(clang.news(), ["board.c", "link", "wires.c"]);

            // Other firmware for the same board.
            let (_, image) = fake::bench(DEVICE, Some(fake::program("idle", &[])));
            assert_eq!(clang.news(), ["? firmware.c", "firmware.c", "link"]);
            assert_ne!(image.hash, first.hash);
            // And back again.
            assert_eq!(fake::bench(DEVICE, blink()).1.hash, first.hash);
            assert_eq!(clang.news(), Vec::<String>::new());

            // Firmware in two files, of which one changes, in a header the other does not
            // use.
            let two = |bytes: u32| {
                let mut code = fake::program("blink", &[]);
                code.files.push(("more.h".into(), format!("#define BYTES {bytes}\n")));
                code.files.push(("more.c".into(), "#include \"more.h\"\nconst unsigned nh_spare = BYTES;\n".into()));
                Some(code)
            };
            fake::bench(DEVICE, two(1));
            assert_eq!(clang.news(), ["? firmware.c", "? more.c", "link", "more.c"]);
            fake::bench(DEVICE, two(2));
            assert_eq!(clang.news(), ["? firmware.c", "? more.c", "link", "more.c"]);
            assert_eq!(clang.versions(), 1);
        },
    );
}

fn pieces(d: &nihilo_ir::Design) -> Pieces<'static> {
    let code = vec![Some(fake::program("blink", &[]))];
    Pieces { circuit_files: fake::CIRCUIT, circuit: fake::circuit(d), code, bodies: None }
}

/// Nobody ever starts half a program, whoever builds what at the same time.
#[test]
fn several_builds_at_a_time() {
    let mut p = fake::project(DEVICE);
    p.root = fresh("several_builds_at_a_time");
    let d = fake::compile(&p);
    std::thread::scope(|scope| {
        let builds: Vec<_> = (0..4).map(|_| scope.spawn(|| assemble(&p, &d, &pieces(&d)).unwrap())).collect();
        let images: Vec<Image> = builds.into_iter().map(|b| b.join().unwrap()).collect();
        assert!(images.iter().all(|i| i.hash == images[0].hash && i.exe == images[0].exe));
        assert_eq!(try_out(DEVICE, &images[0]), (5.0, BLINKS));
    });
    std::fs::remove_dir_all(&p.root).unwrap();
}

/// Whoever comes second waits for the first instead of compiling the same beside it.
#[test]
fn several_builds_compile_each_file_once() {
    let test = "several_builds_compile_each_file_once";
    with_logged_clang(
        test,
        || fresh(test),
        |mut clang| {
            let p = fake::project(DEVICE);
            let d = fake::compile(&p);
            std::thread::scope(|s| (0..4).for_each(|_| drop(s.spawn(|| assemble(&p, &d, &pieces(&d)).unwrap()))));
            let news = clang.news();
            let compiled: Vec<&String> = news.iter().filter(|n| !n.starts_with('?')).collect();
            let mut once = compiled.clone();
            once.dedup();
            assert!(compiled.len() > 10 && compiled == once, "{compiled:?}");
        },
    );
}

#[test]
fn a_model_with_a_mistake() {
    let dir = fresh("a_model_with_a_mistake");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry/test/button/package.nhl");
    let package = dir.join("test/broken");
    std::fs::create_dir_all(&package).unwrap();
    let text = std::fs::read_to_string(&from).unwrap();
    assert!(text.contains("behavior \"relay.c\""), "{text}");
    std::fs::write(package.join("package.nhl"), text.replace("part Button", "part Knob").replace("part Relay", "part Broken")).unwrap();
    let relay = |line: &str| std::fs::write(package.join("relay.c"), format!("#include \"nh_model.h\"\n\n{line}\n")).unwrap();
    let source = DEVICE
        .replace("test/button", "test/broken")
        .replace("harness {", "b: Broken\n b.VDD -- VDD\n b.VSS -- GND\n b.IN -- GND\n b.A -- VDD\n b.B -- GND\n harness {");
    let complaint = |line: &str| {
        relay(line);
        let mut p = fake::project(&source);
        p.registry.add_dir(&dir);
        let d = fake::compile(&p);
        assemble(&p, &d, &pieces(&d)).unwrap_err().0.remove(0)
    };
    let e = complaint("int relay = NH_NOTHING;");
    let at = e.span.as_ref().unwrap();
    assert_eq!((e.code.as_str(), at.file.as_str(), at.line), ("S010", "test/broken/relay.c", 3));
    assert!(e.message.contains("NH_NOTHING"), "{}", e.message);
    let e = complaint("const nh_model replay = {0};");
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S010", "test/broken/relay.c does not define `relay`"));
    std::fs::remove_dir_all(&dir).unwrap();
}
