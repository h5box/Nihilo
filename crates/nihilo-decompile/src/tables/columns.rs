//! What a column is, by its name, and what its cells mean.

use nihilo_ir::Layer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Designator,
    Value,
    Comment,
    Footprint,
    Lcsc,
    /// Number of some supplier, which may be LCSC.
    Supplier,
    Mpn,
    Maker,
    Description,
    X,
    Y,
    /// Place of the first pad.
    FirstX,
    FirstY,
    /// How many pads there are.
    Pads,
    Rotation,
    Side,
    Mirror,
    Absent,
    Fitted,
}

use Column::*;

/// Names in lower case without anything but letters and digits. Of several names
/// for one column in the same list, the one further up is meant.
const NAMES: &[(&str, Column)] = &[
    ("designator", Designator),
    ("designators", Designator),
    ("refdes", Designator),
    ("reference", Designator),
    ("references", Designator),
    ("referencedesignator", Designator),
    ("referencedesignators", Designator),
    ("refdesignator", Designator),
    ("refdesignators", Designator),
    ("partreference", Designator),
    ("componentname", Designator),
    ("ref", Designator),
    ("refs", Designator),
    ("parts", Designator),
    ("part", Designator),
    ("component", Designator),
    ("位号", Designator),
    ("元件位号", Designator),
    ("bauteil", Designator),
    ("value", Value),
    ("val", Value),
    ("designation", Value),
    ("partvalue", Value),
    ("componentvalue", Value),
    ("wert", Value),
    ("comment", Comment),
    ("comments", Comment),
    ("name", Comment),
    ("注释", Comment),
    ("footprint", Footprint),
    ("package", Footprint),
    ("pattern", Footprint),
    ("pcbfootprint", Footprint),
    ("footprintname", Footprint),
    ("decal", Footprint),
    ("pcbdecal", Footprint),
    ("packagetype", Footprint),
    ("封装", Footprint),
    ("gehäuse", Footprint),
    ("lcsc", Lcsc),
    ("lcscpart", Lcsc),
    ("lcscpartnumber", Lcsc),
    ("lcscpartno", Lcsc),
    ("lcscpn", Lcsc),
    ("lcsccode", Lcsc),
    ("jlcpart", Lcsc),
    ("jlcpcbpart", Lcsc),
    ("jlcpcbpartnumber", Lcsc),
    ("jlcpcbpartno", Lcsc),
    ("supplierpart", Supplier),
    ("supplierpartnumber", Supplier),
    ("supplierpartnumber1", Supplier),
    ("supplierandref", Supplier),
    ("supplierref", Supplier),
    ("orderno", Supplier),
    ("ordernumber", Supplier),
    ("mpn", Mpn),
    ("manufacturerpart", Mpn),
    ("manufacturerpartnumber", Mpn),
    ("manufacturerpartnumber1", Mpn),
    ("manufacturerpartno", Mpn),
    ("manufacturerpn", Mpn),
    ("mfrpart", Mpn),
    ("mfrpartnumber", Mpn),
    ("mfrpn", Mpn),
    ("mfgpart", Mpn),
    ("mfgpartnumber", Mpn),
    ("mfgpn", Mpn),
    ("partnumber", Mpn),
    ("partno", Mpn),
    ("manufacturer", Maker),
    ("manufacturer1", Maker),
    ("manufacturername", Maker),
    ("maker", Maker),
    ("mfr", Maker),
    ("mfg", Maker),
    ("description", Description),
    ("desc", Description),
    ("midx", X),
    ("centerx", X),
    ("centrex", X),
    ("posx", X),
    ("positionx", X),
    ("xpos", X),
    ("locationx", X),
    ("x", X),
    ("xcoord", X),
    ("xlocation", X),
    ("refx", X),
    ("midy", Y),
    ("centery", Y),
    ("centrey", Y),
    ("posy", Y),
    ("positiony", Y),
    ("ypos", Y),
    ("locationy", Y),
    ("y", Y),
    ("ycoord", Y),
    ("ylocation", Y),
    ("refy", Y),
    ("padx", FirstX),
    ("pady", FirstY),
    ("pad1x", FirstX),
    ("pad1y", FirstY),
    ("pins", Pads),
    ("pincount", Pads),
    ("rotation", Rotation),
    ("rot", Rotation),
    ("angle", Rotation),
    ("orientation", Rotation),
    ("rotate", Rotation),
    ("drehung", Rotation),
    ("winkel", Rotation),
    ("layer", Side),
    ("side", Side),
    ("tb", Side),
    ("topbottom", Side),
    ("mountside", Side),
    ("boardside", Side),
    ("placementside", Side),
    ("mountingside", Side),
    ("mirror", Mirror),
    ("mirrored", Mirror),
    ("dnp", Absent),
    ("dnf", Absent),
    ("donotpopulate", Absent),
    ("donotplace", Absent),
    ("notfitted", Absent),
    ("fitted", Fitted),
    ("populate", Fitted),
];

/// The column a heading stands for, how far down the list its name is, and the unit
/// in it.
pub fn named(heading: &str) -> Option<(Column, usize, Option<f64>)> {
    let name: String = heading.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let find = |name: &str| NAMES.iter().position(|(n, _)| *n == name).map(|i| (NAMES[i].1, i));
    if let Some((column, rank)) = find(&name) {
        return Some((column, rank, None));
    }
    // `Center-X(mm)`, `PosX_mil`
    let units =
        [("mils", 0.0254), ("mil", 0.0254), ("mm", 1.0), ("inches", 25.4), ("inch", 25.4), ("in", 25.4), ("degrees", 0.0), ("deg", 0.0)];
    units.iter().find_map(|(suffix, mm)| {
        let (column, rank) = find(name.strip_suffix(suffix)?)?;
        match column {
            X | Y | FirstX | FirstY => Some((column, rank, Some(*mm))),
            Rotation => Some((column, rank, None)),
            _ => None,
        }
    })
}

/// `12.5`, `12,5`, `-3`
pub fn decimal(text: &str) -> Option<f64> {
    let text = text.trim();
    let point = if text.contains('.') { text.replace(',', "") } else { text.replace(',', ".") };
    point.parse().ok().filter(|v: &f64| v.is_finite())
}

/// `1240.496mil`: the number as written and its unit, or that of the column.
pub fn length(cell: &str, unit: Option<f64>) -> Option<(f64, Option<f64>)> {
    let lower = cell.trim().to_ascii_lowercase();
    let own = [("mils", 0.0254), ("mil", 0.0254), ("mm", 1.0), ("inch", 25.4), ("in", 25.4), ("\"", 25.4)]
        .iter()
        .find_map(|(suffix, mm)| Some((lower.strip_suffix(suffix)?, *mm)));
    match own {
        Some((number, mm)) => Some((decimal(number)?, Some(mm))),
        None => Some((decimal(&lower)?, unit)),
    }
}

pub fn side(cell: &str) -> Option<Layer> {
    let cell = cell.trim().to_ascii_lowercase();
    match cell.as_str() {
        "" => None,
        "f" | "f.cu" | "comp" | "component" | "component side" | "primary" | "1" => Some(Layer::Top),
        "solder" | "solder side" | "secondary" | "2" => Some(Layer::Bottom),
        c if c.starts_with(['t']) || c.starts_with("front") => Some(Layer::Top),
        c if c.starts_with(['b']) => Some(Layer::Bottom),
        _ => None,
    }
}

pub fn is_yes(cell: &str) -> bool {
    matches!(
        cell.trim().to_ascii_lowercase().as_str(),
        "1" | "y" | "yes" | "true" | "x" | "m" | "dnp" | "dnf" | "do not populate" | "excluded from board" | "dnp;"
    )
}

pub fn is_no(cell: &str) -> bool {
    matches!(cell.trim().to_ascii_lowercase().as_str(), "0" | "n" | "no" | "false" | "not fitted" | "dnp" | "dnf")
}

/// What programs write where nobody has written a value: KiCad `~`, Altium the name
/// of the field.
pub fn is_blank(value: &str) -> bool {
    matches!(value.trim(), "" | "~" | "*" | "-" | "?" | "Comment" | "=Comment" | "Value" | "=Value")
}

/// Values that mean that the place stays empty.
pub fn is_absent(value: &str) -> bool {
    let words: Vec<String> = value.split(|c: char| !c.is_alphanumeric()).map(str::to_ascii_lowercase).collect();
    words.iter().any(|w| matches!(w.as_str(), "dnp" | "dnf" | "dni" | "nofit" | "unpopulated"))
}
