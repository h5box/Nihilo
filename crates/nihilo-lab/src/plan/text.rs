//! Texts with numbers in them. `{}` stands for a number.

/// A text that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub numbers: Vec<f64>,
    /// The whole line it is in.
    pub line: String,
    /// Where the text ends.
    pub end: usize,
}

pub const NUMBER: &str = "{}";

/// The first place where the text is, together with its end: a number has to be
/// followed by something, or more of it may be on the way.
pub fn find(wanted: &str, heard: &str) -> Option<Found> {
    let starts = heard.char_indices().map(|(i, _)| i);
    for start in starts {
        let Some((len, numbers)) = fits(wanted, &heard[start..]) else { continue };
        let end = start + len;
        if wanted.ends_with(NUMBER) && matches!(&heard[end..], "" | ".") {
            return None;
        }
        let from = heard[..start].rfind('\n').map_or(0, |i| i + 1);
        let to = heard[end..].find('\n').map_or(heard.len(), |i| end + i);
        return Some(Found { numbers, line: heard[from..to].trim_end().into(), end });
    }
    None
}

/// Length and numbers of the text at the start of `heard`.
fn fits(wanted: &str, heard: &str) -> Option<(usize, Vec<f64>)> {
    let mut numbers = Vec::new();
    let mut at = 0;
    let mut pieces = wanted.split(NUMBER);
    let first = pieces.next()?;
    at += heard[at..].starts_with(first).then_some(first.len())?;
    for piece in pieces {
        let len = number_length(&heard[at..])?;
        numbers.push(heard[at..at + len].parse().ok()?);
        at += len;
        at += heard[at..].starts_with(piece).then_some(piece.len())?;
    }
    Some((at, numbers))
}

/// Characters of the decimal number at the start of `s`.
pub fn number_length(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let sign = usize::from(b.first().is_some_and(|c| *c == b'-' || *c == b'+'));
    let whole = digits(sign);
    if whole == 0 {
        return None;
    }
    let mut end = sign + whole;
    if b.get(end) == Some(&b'.') && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_texts() {
        let heard = "sentinel 0.1.0\r\nT=-3.5 H=45.0 V=5.02 LOW\r\nT=2";
        let f = find("T={} H={} V={}", heard).unwrap();
        assert_eq!(f.numbers, [-3.5, 45.0, 5.02]);
        assert_eq!(f.line, "T=-3.5 H=45.0 V=5.02 LOW");
        assert_eq!(&heard[f.end..], " LOW\r\nT=2");
        // The number may go on.
        assert_eq!(find("T={}", "T=2"), None);
        assert_eq!(find("T={}", "T=2."), None);
        assert_eq!(find("T={}", "T=2.5"), None);
        assert_eq!(find("T={}", "T=2\r").unwrap().numbers, [2.0]);
        assert_eq!(find("T={}", "T=2.\r").unwrap().numbers, [2.0]);
        assert_eq!(find("0.1.0", heard).unwrap().numbers, [0.0; 0]);
        assert_eq!(find("ERR", heard), None);
        assert_eq!(find("T=x{}", heard), None);
    }
}
