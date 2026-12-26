//! The model of the AT32M412 against the reference manual, the datasheet and the errata sheet of Artery. The tests are C
//! programs in at32m41x/ that play the firmware; rig.h there says how they work. They need no translator.

mod bench;

use bench::Lab;
use std::sync::LazyLock;

static M412: LazyLock<Lab> = LazyLock::new(|| {
    // While blocks are missing, some functions of the shared files have no caller yet.
    Lab::new("at32m41x", "m412", "at32m412", &["-Wno-unused-function"], &[], Some("mcu/stm32f4"))
});

macro_rules! model {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            M412.run(stringify!($name));
        }
    )*};
}
model!(clock flash pins);
