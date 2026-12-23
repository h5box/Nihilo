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
