//! What belongs to a device and is neither a board nor a part from a catalogue.

/// All of it that one device has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bodies {
    /// Volume of the enclosure and of the plungers of its buttons.
    pub case_cm3: f64,
    pub solids: Vec<OwnSolid>,
}

/// A `solid` of the source, or a screw that an assembly puts in.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnSolid {
    pub name: String,
    /// `printed, PLA`
    pub how: String,
    /// In one device.
    pub count: u32,
    pub cm3: f64,
    /// Empty where the source does not say it, or for what is bought.
    pub material: String,
    pub printed: bool,
    pub bought: bool,
    /// There is a STEP file of it, and not only triangles.
    pub exact: bool,
}
