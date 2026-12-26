//! The RP2350 model against its datasheet. The tests are C programs in rp2350/ that play the firmware;
//! bench/mod.rs says how they work. They need no translator.

mod bench;

use bench::Lab;
use std::sync::LazyLock;

static LAB: LazyLock<Lab> = LazyLock::new(|| Lab::new("rp2350", "rp2350", "rp2350", &[], &[], None));

macro_rules! model {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            LAB.run(stringify!($name));
        })*
    };
}
model!(adc clock dma doubles flash hal hal_buses hal_half hal_i2c hal_pulses hal_store hal_usb i2c pins pio power pwm redundancy rom spi time uart usb);
