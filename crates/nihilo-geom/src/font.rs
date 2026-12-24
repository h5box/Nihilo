//! Letters for the silkscreen, drawn with a pen of one width.

use crate::Point;

/// Every glyph as lines through points of a grid, two digits a point: x from 0
/// at its left, y with the baseline at 2, small letters up to 6, capitals up to 8.
const GLYPHS: &[(char, &str)] = &[
    ('0', "12 32 43 47 38 18 07 03 12, 14 36"),
    ('1', "17 28 22, 12 32"),
    ('2', "07 18 38 47 46 02 42"),
    ('3', "07 18 38 47 46 35 15, 35 44 43 32 12 03"),
    ('4', "32 38 04 44"),
    ('5', "48 08 05 35 44 43 32 12 03"),
    ('6', "38 28 06 03 12 32 43 44 35 15 04"),
    ('7', "08 48 12"),
    ('8', "15 06 07 18 38 47 46 35 15 04 03 12 32 43 44 35"),
    ('9', "12 22 44 47 38 18 07 06 15 35 46"),
    ('A', "02 06 28 46 42, 04 44"),
    ('B', "02 08 38 47 46 35 05, 35 44 43 32 02"),
    ('C', "47 38 18 07 03 12 32 43"),
    ('D', "02 08 28 46 44 22 02"),
    ('E', "42 02 08 48, 05 35"),
    ('F', "02 08 48, 05 35"),
    ('G', "47 38 18 07 03 12 32 43 45 25"),
    ('H', "02 08, 42 48, 05 45"),
    ('I', "02 22, 12 18, 08 28"),
    ('J', "03 12 22 33 38"),
    ('K', "02 08, 48 04, 15 42"),
    ('L', "08 02 42"),
    ('M', "02 08 25 48 42"),
    ('N', "02 08 42 48"),
    ('O', "12 32 43 47 38 18 07 03 12"),
    ('P', "02 08 38 47 45 34 04"),
    ('Q', "12 32 43 47 38 18 07 03 12, 24 42"),
    ('R', "02 08 38 47 45 34 04, 24 42"),
    ('S', "47 38 18 07 06 15 35 44 43 32 12 03"),
    ('T', "08 48, 28 22"),
    ('U', "08 03 12 32 43 48"),
    ('V', "08 22 48"),
    ('W', "08 12 26 32 48"),
    ('X', "02 48, 08 42"),
    ('Y', "08 25 48, 25 22"),
    ('Z', "08 48 02 42"),
    ('a', "46 42, 45 36 16 05 03 12 32 43"),
    ('b', "08 02, 05 16 36 45 43 32 12 03"),
    ('c', "45 36 16 05 03 12 32 43"),
    ('d', "48 42, 45 36 16 05 03 12 32 43"),
    ('e', "04 44 45 36 16 05 03 12 32 43"),
    ('f', "12 17 28 38, 05 25"),
    ('g', "46 41 30 10 01, 45 36 16 05 03 12 32 43"),
    ('h', "08 02, 05 16 36 45 42"),
    ('i', "02 06, 08 09"),
    ('j', "16 11 00, 18 19"),
    ('k', "08 02, 36 03, 14 32"),
    ('l', "08 03 12"),
    ('m', "02 06, 05 16 25 22, 25 36 45 42"),
    ('n', "02 06, 05 16 36 45 42"),
    ('o', "12 32 43 45 36 16 05 03 12"),
    ('p', "06 00, 05 16 36 45 43 32 12 03"),
    ('q', "46 40, 45 36 16 05 03 12 32 43"),
    ('r', "02 06, 04 26 36"),
    ('s', "45 36 16 05 14 34 43 32 12 03"),
    ('t', "18 13 22 32, 06 26"),
    ('u', "06 03 12 32 43, 46 42"),
    ('v', "06 22 46"),
    ('w', "06 12 25 32 46"),
    ('x', "02 46, 06 42"),
    ('y', "06 03 12 32 43, 46 41 30 10 01"),
    ('z', "06 46 02 42"),
    ('!', "08 04, 03 02"),
    ('"', "08 06, 28 26"),
    ('#', "12 18, 32 38, 04 44, 06 46"),
    ('$', "47 38 18 07 06 15 35 44 43 32 12 03, 29 21"),
    ('%', "02 48, 08 18 17 07 08, 33 43 42 32 33"),
    ('&', "42 06 07 18 27 26 04 03 12 22 44"),
    ('\'', "08 06"),
    ('(', "19 07 03 11"),
    (')', "09 17 13 01"),
    ('*', "13 37, 17 33, 05 45"),
    ('+', "05 45, 23 27"),
    (',', "13 12 00"),
    ('-', "05 35"),
    ('.', "02 03"),
    ('/', "01 49"),
    (':', "02 03, 05 06"),
    (';', "13 12 00, 15 16"),
    ('<', "47 05 43"),
    ('=', "04 44, 06 46"),
    ('>', "07 45 03"),
    ('?', "07 18 38 47 46 24, 23 22"),
    ('@', "43 32 12 03 07 18 38 47 44 24 26 46"),
    ('[', "19 09 01 11"),
    ('\\', "09 41"),
    (']', "09 19 11 01"),
    ('^', "06 28 46"),
    ('_', "01 41"),
    ('`', "08 16"),
    ('{', "29 18 16 05 14 12 21"),
    ('|', "09 01"),
    ('}', "09 18 16 25 14 12 01"),
    ('~', "05 16 34 45"),
    ('µ', "06 00, 03 12 32 43, 46 42"),
    ('Ω', "02 12 14 05 07 18 38 47 45 34 32 42"),
    ('°', "16 07 18 27 16"),
    ('±', "24 28, 06 46, 02 42"),
];
/// What a character that is missing above looks like.
const BOX: &str = "02 08 48 42 02";

/// Grid steps from the baseline to the top of a capital letter.
const CAPITAL: f64 = 6.0;
const BASELINE: f64 = 2.0;
/// Between two letters, and across a blank.
const GAP: f64 = 2.0;
const BLANK: f64 = 2.0;

/// The lines of a text, in heights of a capital letter. Its middle is at the
/// origin.
pub fn strokes(text: &str) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    let mut left = -0.5 * width(text) * CAPITAL;
    for c in text.chars() {
        for line in glyph(c) {
            let place = |&(x, y): &Point| ((left + x) / CAPITAL, (y - BASELINE) / CAPITAL - 0.5);
            out.push(line.iter().map(place).collect());
        }
        left += advance(c) + GAP;
    }
    out
}

/// From the middle of the first line to that of the last, in heights of a
/// capital letter.
pub fn width(text: &str) -> f64 {
    let letters: f64 = text.chars().map(|c| advance(c) + GAP).sum();
    (letters - GAP).max(0.0) / CAPITAL
}

/// Whether a character comes out as itself.
pub fn has(c: char) -> bool {
    c == ' ' || find(c).is_some()
}

fn find(c: char) -> Option<&'static str> {
    // The micro sign and the Greek letter look the same, as do ohm and omega.
    let c = match c {
        '\u{3bc}' => '\u{b5}',
        '\u{2126}' => '\u{3a9}',
        _ => c,
    };
    GLYPHS.iter().find(|(g, _)| *g == c).map(|g| g.1)
}

fn glyph(c: char) -> Vec<Vec<Point>> {
    if c == ' ' {
        return Vec::new();
    }
    let lines = find(c).unwrap_or(BOX);
    let point = |p: &str| {
        let mut digits = p.bytes().map(|b| f64::from(b - b'0'));
        (digits.next().unwrap_or(0.0), digits.next().unwrap_or(0.0))
    };
    lines.split(", ").map(|line| line.split(' ').map(point).collect()).collect()
}

fn advance(c: char) -> f64 {
    glyph(c).iter().flatten().map(|p| p.0).reduce(f64::max).unwrap_or(BLANK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_printable_character_is_drawn() {
        for c in ' '..='~' {
            assert!(c == ' ' || GLYPHS.iter().filter(|g| g.0 == c).count() == 1, "{c}");
            assert!(has(c), "{c}");
        }
        for (c, lines) in GLYPHS {
            for line in lines.split(", ") {
                assert!(line.split(' ').count() >= 2, "{c}");
                assert!(line.split(' ').all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit())), "{c}");
            }
        }
    }

    #[test]
    fn a_text_is_centred() {
        assert_eq!(width("HI"), (4.0 + 2.0 + 2.0) / 6.0);
        assert_eq!(width(""), 0.0);
        let all: Vec<Point> = strokes("HI").concat();
        let (low, high) = all.iter().fold((9.0f64, -9.0f64), |(a, b), p| (a.min(p.0), b.max(p.0)));
        assert_eq!((low, high), (-0.5 * width("HI"), 0.5 * width("HI")));
        assert!(all.iter().all(|p| p.1.abs() <= 0.5));
        assert!(!has('\u{4e2d}'));
        assert_eq!(strokes("\u{4e2d}").concat().len(), 5);
        assert_eq!(strokes("\u{3bc}\u{2126}"), strokes("\u{b5}\u{3a9}"));
    }
}
