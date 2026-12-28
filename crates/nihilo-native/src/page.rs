//! The simulated device as a module of WebAssembly, for a page on which people play with it. It is the
//! [small form](crate::small); `rt/web` stands where the system stands in a program. A page speaks to it as a
//! [`Session`](crate::Session) speaks to its process, with the requests that are made here.

use crate::build::build_page;
use crate::firmware::Firmware;
use crate::number::Numbers;
use crate::session::{SessionOptions, beginning_of, first_request, request_of};
use crate::small::{form_of, lacks};
use crate::{RunOptions, Within};
use nihilo_ir::{Action, Design, Diag, Diags, Fidelity, PartId, PinRef, Scenario};
use nihilo_lang::Project;
use std::path::PathBuf;

/// Of the code of others that is in the module: whoever hands on a page hands this on, too.
pub const LICENCE: &str = include_str!("../rt/web/musl/COPYRIGHT");

/// The module. Refused for parts that the small form has no rule for.
pub fn build(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<PathBuf, Diags> {
    let lacking: Diags = Diags(lacks(d));
    if lacking.has_errors() { Err(lacking) } else { build_page(p, d, firmware, form_of(d)) }
}

/// What follows the number of the request that starts one device: every value of the design.
pub fn start(d: &Design) -> Vec<u8> {
    first_request(d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }, &Default::default()).0
}

/// What follows the number of the request that begins a story in which nothing happens by itself. Its second eight bytes
/// are the temperature of the air, C, as an `f64`.
/// `within`: with what the form was tried, see [`crate::small::Range::within`].
pub fn begin(d: &Design, seconds: f64, within: Vec<Within>) -> Result<Vec<u8>, Diag> {
    let nothing = Scenario {
        name: String::new(),
        duration: seconds,
        ambient_c: 25.0,
        nodes: 1,
        chain: None,
        judge: false,
        seldom: None,
        air: Vec::new(),
        steps: Vec::new(),
        cuts: Vec::new(),
        expects: Vec::new(),
        origin: None,
    };
    beginning_of(d, &nothing, &RunOptions { within, ..RunOptions::default() })
}

/// What follows the number of the request that does this to the device.
pub fn act(d: &Design, action: &Action) -> Result<Vec<u8>, Diag> {
    request_of(d, action)
}

/// How the module counts the stimuli.
pub fn knob(d: &Design, part: PartId, name: &str) -> Option<usize> {
    crate::board::knob(d, part, name).map(|(number, _)| number)
}

/// How it counts the pins.
pub fn pin(d: &Design, pin: PinRef) -> usize {
    Numbers::of(d).pin(pin)
}

/// A parameter of this element of a part, by which the module is asked for its current.
pub fn param(d: &Design, part: PartId, element: usize) -> Option<usize> {
    let e = d.parts[part].elements.get(element)?;
    Numbers::of(d).param(d, part, &e.name, e.kind.params().first()?.0)
}
