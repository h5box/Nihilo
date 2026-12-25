//! Addresses in what a model says about firmware, with the function they lie in.

use crate::elf::Elf;
use crate::firmware::Firmware;
use nihilo_ir::PartId;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// The functions of the firmware of each controller, by address.
#[derive(Clone, Debug, Default)]
pub struct Functions(Arc<BTreeMap<PartId, Vec<Function>>>);

/// Where it is, and its name
type Function = (Range<u32>, String);

/// Before the address of an instruction in a sentence of a model
const AT: &str = " at 0x";

impl Functions {
    pub fn of(firmware: &[Firmware]) -> Functions {
        // A file that nobody can read is refused by who translates it.
        let read = |f: &Firmware| Elf::parse(&std::fs::read(&f.elf).ok()?).ok();
        Functions(Arc::new(firmware.iter().filter_map(|f| Some((f.chip, functions(&read(f)?, f.image.len())))).collect()))
    }

    /// `illegal instruction 0xdefe at 0x08000c62` becomes `.. at 0x08000c62 in hal_adc_read()`.
    pub fn name(&self, part: PartId, text: String) -> String {
        let Some(functions) = self.0.get(&part) else { return text };
        let (mut named, mut rest) = (String::with_capacity(text.len()), text.as_str());
        while let Some(found) = rest.find(AT) {
            let digits = &rest[found + AT.len()..];
            let count = digits.bytes().take_while(u8::is_ascii_hexdigit).count();
            let (before, after) = rest.split_at(found + AT.len() + count);
            named.push_str(before);
            if let Some(name) = u32::from_str_radix(&digits[..count], 16).ok().and_then(|at| function(functions, at)) {
                named.push_str(&format!(" in {name}()"));
            }
            rest = after;
        }
        named + rest
    }
}

/// A function as large as the whole flash, `image` bytes, is what `Elf::wrap` makes of a finished image: it tells nothing.
fn functions(elf: &Elf, image: usize) -> Vec<Function> {
    let sized = elf.symbols.iter().filter(|s| s.function && s.defined && s.size > 0 && (s.size as usize) < image && !s.name.is_empty());
    let mut all: Vec<_> = sized.map(|s| (s.address..s.address.saturating_add(s.size), s.name.clone())).collect();
    // One body can have several names; the first of the alphabet is always the same one.
    all.sort_by(|a, b| (a.0.start, a.0.end, &a.1).cmp(&(b.0.start, b.0.end, &b.1)));
    all.dedup_by(|next, kept| next.0.start == kept.0.start);
    all
}

fn function(functions: &[Function], at: u32) -> Option<&str> {
    let (range, name) = functions[..functions.partition_point(|f| f.0.start <= at)].last()?;
    range.contains(&at).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thumb;

    #[test]
    fn a_finished_image_has_none() {
        let isa = thumb::Core::parse("cortex-m4").unwrap();
        let bytes = [0; 64];
        let elf = Elf::parse(&Elf::wrap(&bytes, 0x0800_0000, &isa)).unwrap();
        assert_eq!(elf.symbols.iter().filter(|s| s.function).count(), 1);
        assert_eq!(functions(&elf, bytes.len()), []);
    }

    #[test]
    fn addresses_get_their_function() {
        let functions = vec![(0x100..0x120, "main".to_string()), (0x0800_0c00..0x0800_0c80, "hal_adc_read".to_string())];
        let functions = Functions(Arc::new(BTreeMap::from([(3, functions)])));
        for (said, named) in [
            ("illegal instruction 0xdefe at 0x08000c62", "illegal instruction 0xdefe at 0x08000c62 in hal_adc_read()"),
            ("illegal instruction 0x00000000 at 0x0100", "illegal instruction 0x00000000 at 0x0100 in main()"),
            ("a write at 0x011f, which is not aligned, at 0x0120", "a write at 0x011f in main(), which is not aligned, at 0x0120"),
            ("the vector table at 0x08000000", "the vector table at 0x08000000"),
            ("nothing at 0x", "nothing at 0x"),
            ("too long at 0x100000100", "too long at 0x100000100"),
        ] {
            assert_eq!(functions.name(3, said.into()), named);
            assert_eq!(functions.name(2, said.into()), said);
        }
    }
}
