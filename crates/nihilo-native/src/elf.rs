//! Reads the ELF files that lld writes for microcontrollers. No number in them is trusted:
//! a broken file gives an error that says what is wrong with it.

use crate::ops::InstructionSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elf {
    /// [`RISC_V`] or [`ARM`].
    pub machine: u32,
    pub entry: u32,
    pub segments: Vec<Segment>,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
}

/// Something to be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Where the program sees it.
    pub address: u32,
    /// Where it is kept until then: start values of variables lie in flash.
    pub stored: u32,
    pub bytes: Vec<u8>,
    /// Where the bytes stand in the file.
    pub offset: u32,
    /// Including what is not in the file because it starts as zero.
    pub size: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub address: u32,
    /// Where it lies in the file.
    pub offset: u32,
    pub size: u32,
    /// Takes up memory while the program runs.
    pub allocated: bool,
    pub executable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub address: u32,
    pub size: u32,
    pub function: bool,
    /// Other files can use it.
    pub global: bool,
    /// By this file, not only used in it.
    pub defined: bool,
}

/// A part of the file with a name for messages.
#[derive(Clone, Copy)]
struct View<'a> {
    bytes: &'a [u8],
    what: &'static str,
}

impl<'a> View<'a> {
    fn part(self, at: u32, size: u32, what: &'static str) -> Result<View<'a>, String> {
        let end = u64::from(at) + u64::from(size);
        let bytes = self.bytes.get(at as usize..end as usize).ok_or_else(|| format!("{what} lies outside of {}", self.what))?;
        Ok(View { bytes, what })
    }
    /// `count` records of `size` bytes that begin with `known` bytes we read.
    fn records(self, at: u32, count: u32, size: u32, known: u32, what: &'static str) -> Result<impl Iterator<Item = View<'a>>, String> {
        if count > 0 && size < known {
            return Err(format!("{what} has records of {size} bytes"));
        }
        let total = count.checked_mul(size).ok_or_else(|| format!("{what} is too long"))?;
        let all = self.part(at, total, what)?;
        Ok(all.bytes.chunks_exact(size.max(1) as usize).map(move |bytes| View { bytes, what }))
    }
    /// Only for offsets inside of what [`View::part`] has checked.
    fn half(self, at: usize) -> u32 {
        u32::from(u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]]))
    }
    fn word(self, at: usize) -> u32 {
        self.half(at) | self.half(at + 2) << 16
    }
    /// The text at `at` up to the next zero.
    fn text(self, at: u32) -> Result<String, String> {
        let rest = self.bytes.get(at as usize..).unwrap_or_default();
        let end = rest.iter().position(|b| *b == 0).ok_or_else(|| format!("a name lies outside of {}", self.what))?;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}

const PROGRAM_LOAD: u32 = 1;
const SECTION_SYMBOLS: u32 = 2;
const SECTION_NO_BITS: u32 = 8;
const FLAG_ALLOCATED: u32 = 2;
const FLAG_EXECUTABLE: u32 = 4;
const SYMBOL_FUNCTION: u8 = 2;
const PROGRAM: u32 = 2;
const OBJECT: u32 = 1;
pub const RISC_V: u32 = 243;
/// Bit 0 of the address of a function says that it is Thumb. It is cleared here.
pub const ARM: u32 = 40;

impl Elf {
    /// The bytes of a flash as a program. One function stands for all of it, because
    /// nobody knows more.
    pub fn wrap(image: &[u8], base: u32, isa: &dyn InstructionSet) -> Vec<u8> {
        const HEAD: u32 = 52;
        const SEGMENT: u32 = 32;
        const NAMES: &[u8] = b"\0image\0.text\0.symtab\0.strtab\0";
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let halves = |a: u32, b: u32| a | b << 16;
        let size = image.len() as u32;
        let text = HEAD + SEGMENT;
        let symbols = (text + size).next_multiple_of(4);
        let names = symbols + 32;
        let sections = (names + NAMES.len() as u32).next_multiple_of(4);
        let (machine, flags) = isa.elf();

        let mut out = b"\x7fELF\x01\x01\x01".to_vec();
        out.resize(16, 0);
        out.extend(words(&[halves(PROGRAM, machine), 1, base, HEAD, sections, flags, halves(HEAD, SEGMENT), halves(1, 40), halves(4, 3)]));
        out.extend(words(&[PROGRAM_LOAD, text, base, base, size, size, 5, 4]));
        out.extend(image);
        out.resize(symbols as usize, 0);
        // Nothing, then `image`: a global function in the first section.
        out.extend([0; 16]);
        out.extend(words(&[1, base, size, halves(0x12, 1)]));
        out.extend(NAMES);
        out.resize(sections as usize, 0);
        let executable = FLAG_ALLOCATED | FLAG_EXECUTABLE;
        out.extend([0; 40]);
        out.extend(words(&[7, 1, executable, base, text, size, 0, 0, 4, 0]));
        out.extend(words(&[13, SECTION_SYMBOLS, 0, 0, symbols, 32, 3, 1, 4, 16]));
        out.extend(words(&[21, 3, 0, 0, names, NAMES.len() as u32, 0, 0, 1, 0]));
        out
    }

    /// A program, as the linker writes it.
    pub fn parse(bytes: &[u8]) -> Result<Elf, String> {
        Self::read(bytes, PROGRAM)
    }
    /// What the linker reads. Addresses count from the start of a section.
    pub fn parse_object(bytes: &[u8]) -> Result<Elf, String> {
        Self::read(bytes, OBJECT)
    }

    fn read(bytes: &[u8], kind: u32) -> Result<Elf, String> {
        let file = View { bytes, what: "the file" };
        let head = file.part(0, 52, "the header")?;
        if head.bytes[..4] != *b"\x7fELF" {
            return Err("this is no ELF file".into());
        }
        // 32 bits, least significant byte first.
        let machine = head.half(18);
        if head.bytes[4..6] != [1, 1] || head.half(16) != kind || ![RISC_V, ARM].contains(&machine) {
            return Err(format!("this is no {} for RV32 or Arm", if kind == PROGRAM { "program" } else { "object" }));
        }
        let mut segments = Vec::new();
        for p in file.records(head.word(28), head.half(44), head.half(42), 32, "the table of segments")? {
            if p.word(0) == PROGRAM_LOAD {
                let (at, stored_size) = (p.word(4), p.word(16));
                let content = file.part(at, stored_size, "a segment")?;
                segments.push(Segment {
                    address: p.word(8),
                    stored: p.word(12),
                    bytes: content.bytes.to_vec(),
                    offset: at,
                    size: p.word(20),
                });
            }
        }
        let headers: Vec<View> = file.records(head.word(32), head.half(48), head.half(46), 40, "the table of sections")?.collect();
        // Contents of the section a field of another one points at.
        let linked = |index: u32, what| {
            let s = headers.get(index as usize).ok_or_else(|| format!("{what} is missing"))?;
            if s.word(4) == SECTION_NO_BITS { file.part(0, 0, what) } else { file.part(s.word(16), s.word(20), what) }
        };
        let mut sections = Vec::new();
        let mut symbols = Vec::new();
        for s in &headers {
            let names = linked(head.half(50), "the names of sections")?;
            let flags = s.word(8);
            sections.push(Section {
                name: names.text(s.word(0))?,
                address: s.word(12),
                offset: s.word(16),
                size: s.word(20),
                allocated: flags & FLAG_ALLOCATED != 0,
                executable: flags & FLAG_EXECUTABLE != 0,
            });
            if s.word(4) != SECTION_SYMBOLS {
                continue;
            }
            let names = linked(s.word(24), "the names of symbols")?;
            let size = s.word(36);
            let count = s.word(20).checked_div(size).ok_or("the table of symbols has records of 0 bytes")?;
            for y in file.records(s.word(16), count, size, 16, "the table of symbols")? {
                let function = y.bytes[12] & 15 == SYMBOL_FUNCTION;
                symbols.push(Symbol {
                    name: names.text(y.word(0))?,
                    address: y.word(4) & !u32::from(function && machine == ARM),
                    size: y.word(8),
                    function,
                    global: y.bytes[12] >> 4 != 0,
                    defined: y.half(14) != 0,
                });
            }
        }
        Ok(Elf { machine, entry: head.word(24) & !u32::from(machine == ARM), segments, sections, symbols })
    }
}
