mod fake;

use nihilo_ir::Fidelity;
use nihilo_native::{RunOptions, Session, SessionOptions, run_scenario};

const DEVICE: &str = r#"
use test/chip, test/terminal, test/button, passive, world/bench-supply
device Bench {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    chip.P1 -- key: Button -- GND
    chip.P0 -- led: Res(1k) -- GND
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
scenario press for 100ms {
    at 10ms press key for 5ms
    at 30ms press key for 5ms
    expect term "abcd" by 40ms
    expect volts VDD 4.9V..5.1V from 1ms
}
"#;

#[test]
fn smoke() {
    let (d, image) = fake::bench(DEVICE, Some(fake::program("poll", &[])));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
    assert!(r.passed);
}

#[test]
fn everything() {
    let (d, image) = fake::bench(fake::EVERYTHING, Some(fake::program("chaos", &[])));
    let sc = fake::scenario(&d, "everything");
    let mut s = fake::witnessed(&image, &d, sc);
    let r = run_scenario(&mut s, &d, sc, &RunOptions { waves: vec![0, 1, 2, 3, 4], frames_every: Some(0.005) }).unwrap();
    for c in &r.checks {
        println!("{} {} {:?} {}", c.text, c.passed, c.at, c.measured);
    }
    println!("{:?} {}", r.nodes[0].consoles, r.host_seconds);
    for l in r.nodes[0].log.iter().take(60) {
        println!("{:?}", l);
    }
    println!("{} lines, {} events, {} parts", r.nodes[0].log.len(), s.seen().unwrap()[0].len(), d.parts.len());
    println!("{:?}", r.nodes[0].firmware);
    println!("{:?}", r.nodes[0].frames.iter().map(|f| (f.part, f.at)).collect::<Vec<_>>());
    println!("{:?}", r.nodes[0].waves.iter().map(|f| (f.net, f.points.len())).collect::<Vec<_>>());
    println!("{}", s.snapshot().unwrap().bytes().len());
}
