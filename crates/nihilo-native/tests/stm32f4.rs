//! The STM32F4 model against its reference manual. The tests are C programs in stm32f4/ that
//! play the firmware; rig.h there says how they work. They need no translator. Those that are
//! called `hal..` run the drivers of the package on this computer, see program.h.

mod bench;
mod fake;

use bench::Lab;
use nihilo_native::{RunOptions, run_scenario};
use std::path::Path;
use std::sync::LazyLock;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

static F405: LazyLock<Lab> = LazyLock::new(|| {
    // What the bus and the drivers have to do is the same for every STM32.
    let shared = ["hal_i2c.c", "hal_pulses.c", "i2c_target.h", "rtc.c"].map(|f| format!("stm32/{f}"));
    Lab::new("stm32f4", "f405", "stm32f405", &["-DSTM32F405"], &shared, &[])
});

macro_rules! model {
    ($chip:ident $lab:ident: $($name:ident)*) => {
        mod $chip {
            $(#[test]
            fn $name() {
                super::$lab.run(stringify!($name));
            })*
        }
    };
}
model!(stm32f405 F405: adc can clock crc dac dma flash hal hal_buses hal_i2c hal_motor hal_pulses hal_store hal_usb i2c pins rng rtc spi spi_target timer usart usb watchdog);

/// The second device beside the package; the first is played with those of all packages.
#[test]
fn a_computer_finds_a_serial_port() {
    let from = Path::new(ROOT).join("registry/mcu/stm32f4/test/usb");
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file("stm32f4-usb");
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::copy(from.join("main.c"), p.root.join("main.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert_eq!(d.scenarios.len(), 6);
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}
