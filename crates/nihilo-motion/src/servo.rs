//! A bus servo that hears a place alone, without its wire and firmware. For watching how a machine moves: what comes out of it never says that
//! something passes. `rt/nh_servo.h` says what each value means; the values are those of the servo's package and of what its registers were told,
//! nothing is fitted.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// C files for the simulator, beside [`ENGINE`](crate::ENGINE) and [`MATH`](crate::MATH).
pub const SERVO: &[(&str, &str)] =
    &[("nh_servo.h", include_str!("../../nihilo-native/rt/nh_servo.h")), ("nh_servo.c", include_str!("../../nihilo-native/rt/nh_servo.c"))];

macro_rules! servo {
    ($($name:ident)*) => {
        /// `nh_servo`.
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct Servo { $(pub $name: f64),* }

        impl Servo {
            /// The values with their names in C.
            pub fn values(&self) -> Vec<(&'static str, f64)> {
                vec![$((stringify!($name), self.$name)),*]
            }
        }
    };
}
servo! {
    kt ohms viscous friction by_motor by_load still still_by_motor still_by_load still_by_motor2 still_by_load2 slow steep gear
    gain most fast rises steps dead least beat low blocked patience holds hot idle winding follows housing surrounds
}

impl Servo {
    /// As a table in C.
    pub fn table(&self, symbol: &str) -> String {
        let mut out = format!("#include \"nh_servo.h\"\n\nconst nh_servo {symbol} = {{");
        for (i, (name, x)) in self.values().into_iter().enumerate() {
            let _ = write!(out, "{}.{name} = {x:e}", if i > 0 { ", " } else { "" });
        }
        out + "};\n"
    }
}
