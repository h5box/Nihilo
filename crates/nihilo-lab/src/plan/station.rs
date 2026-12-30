//! The bench a board is tested on: what its instruments do, how exact they are,
//! and how long a person takes. The limits of the plan leave room for all of it.

/// A voltage too low to open any junction feeds the unpowered board through a
/// known resistor.
pub const OHMS_VOLTS: f64 = 0.2;
pub const OHMS_SOURCE: f64 = 1000.0;
/// A reading counts once it moves by less than this share within [`SETTLED`].
pub const STEADY: f64 = 0.01;
pub const SETTLED: f64 = 0.05;
/// Seconds after which a reading counts that never came to rest.
pub const PATIENCE: f64 = 5.0;
/// Seconds after the contact is made at which a reading that climbs may be asked for, if it
/// has come this near to where it ends by then.
pub const WAITS: [f64; 3] = [1.0, 2.0, 5.0];
pub const NEAR: f64 = 0.8;
/// Three looks so many seconds apart tell where a reading ends.
pub const CLIMB: f64 = 20.0;
/// Above this the source voltage and the voltage at the board differ by less
/// than 40 uV, and a meter shows "open".
pub const OPEN: f64 = 5e6;
/// What the supply pins of a chip without power are to a meter: this much or
/// more, ohms. No data sheet says; the models say nothing either.
pub const ASLEEP: f64 = 10e3;
/// The leakage of a chip is a largest value, so a board that shows this much may
/// as well show more, ohms.
pub const LEAKY: f64 = 1e6;

/// What draws a current out of a net of the unpowered board: 1 mA where the net clamps 0.6 V below ground,
/// and with nothing to clamp it no more than this many volts. So does the setting of a meter for diodes.
pub const DROP_VOLTS: f64 = 2.8;
pub const DROP_SOURCE: f64 = 2200.0;
/// A good board has a diode there if it shows no more than this, V.
pub const CLAMPED: f64 = 0.8;
/// By how much the drop of a diode may differ from that of its model, V: an estimate. Silicon at 1 mA has 0.5 V
/// to 0.8 V, and the protection of all chips has one model.
pub const DROP_SPREAD: f64 = 0.2;

/// Resistance of leads and contacts of the supply.
pub const SUPPLY_OHMS: f64 = 0.1;
/// From the power, or the end of the writing, until the station has found and opened the serial port that a
/// board has over USB, s. An estimate: the system takes some tenths of a second, the script looks
/// every twentieth.
pub const OPENS: f64 = 1.0;
/// The same of a quick and of a slow computer, estimates as well.
pub const OPENS_FROM: f64 = 0.2;
pub const OPENS_BY: f64 = 3.0;
/// Driver of a serial adapter that holds its line low, ohms.
pub const ADAPTER_OHMS: f64 = 50.0;
/// Seconds in which the supply must reach its voltage. With the current limited,
/// this is also how long a board with a short is fed.
pub const RISE: f64 = 0.1;
/// Seconds after that in which a chip must have its supply before it is written, an estimate: a supervisor may keep it back,
/// that of TPS3823 for 0.12 s to 0.3 s, and nobody starts the tool before he has seen it come up.
pub const CHIP: f64 = 1.0;
/// Setting of a bench supply and drop in its leads, as a share of the voltage.
pub const SUPPLY_ERROR: f64 = 0.02;
/// Seconds over which volts and amperes are averaged, as a hand-held meter does.
pub const LOOK: f64 = 0.5;
/// Seconds from the moment on which an instrument can be read. Within them somebody does.
pub const MOMENTS: f64 = 10.0;

/// A light that takes less at any moment is dark, a sounder that does is silent, A.
pub const NOTICED: f64 = 20e-6;
/// Average of a light that flashes for a moment every few seconds, A. Below it
/// there is only leakage.
pub const FAINT: f64 = 2e-6;

/// Seconds for which somebody watches a light, which may flash, or waits for a picture.
pub const GAZE: f64 = 2.0;

/// Temperature of a factory hall, °C.
pub const ROOM: (f64, f64) = (15.0, 35.0);

/// Error of a reading in its own unit, for a meter of the 3 1/2 digit class.
pub fn ohms_error(r: f64) -> f64 {
    // The last term is 10 uV of error at the end of the 1 kohm source.
    0.01 * r + 0.3 + r * r / 20e6
}
pub fn farads_error(c: f64) -> f64 {
    0.05 * c + 1e-9
}
pub fn volts_error(v: f64) -> f64 {
    0.01 * v.abs() + 0.01
}
pub fn drop_error(v: f64) -> f64 {
    volts_error(v) + DROP_SPREAD
}
pub fn amps_error(i: f64) -> f64 {
    0.02 * i.abs() + 0.1e-3
}

/// Seconds of the operator's time.
pub mod time {
    /// Put the board on the contacts, close the lid, type or scan the number.
    pub const LOAD: f64 = 7.0;
    /// Open the lid, sort the board into its box.
    pub const UNLOAD: f64 = 3.0;
    /// Turn the switch to the next contact, read the meter, type what it says.
    pub const READING: f64 = 4.0;
    /// Switch a supply on and see that it comes up.
    pub const POWER: f64 = 2.0;
    /// The programming tool, without anything to do.
    pub const FLASH: f64 = 5.0;
    /// Look at something or listen, and answer.
    pub const LOOK: f64 = 2.5;
    /// See that one part is there, and answer.
    pub const GLANCE: f64 = 1.5;
    /// Put a plug into its socket, and take it out again after the test.
    pub const PLUG: f64 = 3.0;
    /// Press a button.
    pub const PRESS: f64 = 1.5;
    /// Hot air until a sensor has got warm.
    pub const WARM: f64 = 8.0;
}
