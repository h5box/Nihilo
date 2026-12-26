//! The RP2040 model against its datasheet. What it shares with the RP2350 is held against the tests of that one, with
//! the addresses, the clock and the interrupts of this one; its own blocks have their own tests. bench/mod.rs says how
//! they work.

mod bench;

use bench::Lab;
use std::sync::LazyLock;

const SHARED: &[&str] = &[
    "adc.c",
    "pwm.c",
    "spi.c",
    "uart.c",
    "usb_wire.h",
    "hal.c",
    "hal_buses.c",
    "hal_half.c",
    "hal_i2c.c",
    "hal_pulses.c",
    "hal_store.c",
    "hal_usb.c",
];

static LAB: LazyLock<Lab> = LazyLock::new(|| {
    let shared: Vec<String> = SHARED.iter().map(|f| format!("rp2350/{f}")).collect();
    Lab::new("rp2040", "rp2040", "rp2040", &[], &shared, Some("mcu/rp2350"))
});

macro_rules! model {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            LAB.run(stringify!($name));
        })*
    };
}
model!(clock dma flash pins power sio adc pwm spi uart hal hal_buses hal_half hal_i2c hal_pulses hal_store hal_usb);
