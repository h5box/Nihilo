//! The model of the AT32M412 against the reference manual, the datasheet and the errata sheet of Artery. The tests are C
//! programs in at32m41x/ that play the firmware; rig.h there says how they work. They need no translator.

mod bench;

use bench::Lab;
use nihilo_lang::{Project, compile};
use nihilo_native::names::model_header;
use std::sync::LazyLock;

static M412: LazyLock<Lab> = LazyLock::new(|| Lab::new("at32m41x", "m412", "at32m412", &[], &[], &["mcu/stm32f4", "mcu/stm32"]));

static M416: LazyLock<Lab> = LazyLock::new(|| Lab::new("at32m41x", "m416", "at32m416", &[], &[], &["mcu/stm32f4", "mcu/stm32"]));

macro_rules! model {
    ($lab:ident: $($name:ident)*) => {$(
        #[test]
        fn $name() {
            $lab.run(stringify!($name));
        }
    )*};
}
model!(M416: can_fd);
model!(M412: adc analog buses can clock flash pins rtc serial timer watchdog);

/// names.h is what the model gets of its package when it is part of a device.
#[test]
fn names_are_those_of_the_package() {
    let mut p = Project::detached();
    let device = "use mcu/at32m41x\nuse passive\nuse world/bench-supply\ndevice Bare {\nnet V 3.3V\nnet GND ground\n\
                  mcu: At32m412cb\nmcu.VDD -- V\nmcu.VSS -- GND\nmcu.BOOT0 -- low: Res(3.3k) -- GND\n\
                  harness { supply: BenchSupply\n supply.P -- V\n supply.N -- GND } }\n";
    p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
    let design = {
        let compiled = compile(&p);
        compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0))
    };
    let id = design.parts.iter().position(|p| p.path == "mcu").unwrap();
    let is = include_str!("at32m41x/names.h").split_once("*/\n").unwrap().1;
    assert!(is == model_header(&design, id), "write into names.h:\n{}", model_header(&design, id));
}
