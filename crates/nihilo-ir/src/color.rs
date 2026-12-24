//! Colours of light, as `#ff8000`.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const BLACK: Rgb = Rgb([0; 3]);

    /// `#rrggbb`
    pub fn parse(text: &str) -> Option<Rgb> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        u32::from_str_radix(digits, 16).ok().map(Rgb::from_code)
    }

    /// From `0xrrggbb`.
    pub fn from_code(code: u32) -> Rgb {
        Rgb([(code >> 16) as u8, (code >> 8) as u8, code as u8])
    }

    pub fn code(self) -> u32 {
        self.0.iter().fold(0, |code, part| code << 8 | u32::from(*part))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{:06x}", self.code())
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        c.to_string()
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(text: String) -> Result<Rgb, String> {
        Rgb::parse(&text).ok_or_else(|| format!("`{text}` is no colour such as `#ff8000`"))
    }
}

/// All colours whose red, green and blue lie each between those of two others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub min: Rgb,
    pub max: Rgb,
}

impl Colors {
    pub fn contains(&self, c: Rgb) -> bool {
        (0..3).all(|i| (self.min.0[i]..=self.max.0[i]).contains(&c.0[i]))
    }
}

/// As in source; a single one is written once.
impl fmt::Display for Colors {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.min)?;
        if self.min == self.max { Ok(()) } else { write!(f, "..{}", self.max) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_and_read() {
        let orange = Rgb([255, 128, 0]);
        assert_eq!((Rgb::parse("#ff8000"), Rgb::parse("#FF8000"), orange.to_string().as_str()), (Some(orange), Some(orange), "#ff8000"));
        for wrong in ["ff8000", "#ff800", "#ff80000", "#+f8000", "#ff800g", "#ff80é", "red", ""] {
            assert_eq!(Rgb::parse(wrong), None, "{wrong}");
        }
        assert_eq!((orange.code(), Rgb::from_code(0xff8000)), (0xff8000, orange));
        assert_eq!(serde_json::to_string(&Colors { min: Rgb::BLACK, max: orange }).unwrap(), r##"{"min":"#000000","max":"#ff8000"}"##);
        assert_eq!(serde_json::from_str::<Rgb>(r##""#0a0b0c""##).unwrap(), Rgb([10, 11, 12]));
        assert!(serde_json::from_str::<Rgb>(r#""green""#).is_err());
    }

    #[test]
    fn between_two_others() {
        let reds = Colors { min: Rgb([32, 0, 0]), max: Rgb([255, 16, 16]) };
        assert!(reds.contains(Rgb([32, 0, 16])) && reds.contains(Rgb([255, 16, 0])));
        assert!(!reds.contains(Rgb([31, 0, 0])) && !reds.contains(Rgb([255, 17, 0])) && !reds.contains(Rgb::BLACK));
        assert_eq!(reds.to_string(), "#200000..#ff1010");
        assert_eq!(Colors { min: reds.min, max: reds.min }.to_string(), "#200000");
    }
}
