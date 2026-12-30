//! What instructions do, by `thumb/lower.rs` and `rt/nh_thumb.h`, against QEMU: programs of random
//! instructions, and all registers and flags compared after each of them.

mod cpu;
#[path = "thumb/translated.rs"]
mod translated;

use cpu::{Random, clang, directory, limited, referee, run};
use nihilo_native::ops::{self, Condition, InstructionSet, Op, TEMP, TEMPS, Value};
use nihilo_native::thumb::insn::*;
use nihilo_native::thumb::{Core, decode, lower};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::process::Command;

const CODE: u32 = 0x10_0000;
const DATA: u32 = 0x40_0000;
const DATA_SIZE: u32 = 1024;
/// Literals are looked for this far around an instruction.
const AROUND: usize = 4096 + 8;
const WORDS: usize = 56;

type State = [u32; WORDS];
const PC: usize = 15;
const FLAGS: usize = 16;
const FPSCR: usize = 22;
const MONITOR: usize = 23;
const SINGLES: usize = 24;

struct Chip {
    core: Core,
    target: &'static str,
    cpu: &'static str,
}
impl Chip {
    /// For the parts of ways.s.
    fn symbol(&self) -> &'static str {
        match self.core {
            Core::M0Plus => "-Wa,-defsym,SMALL=1",
            Core::M3 => "-Wa,-defsym,PLAIN=1",
            Core::M4F => "-Wa,-defsym,LARGE=1",
            Core::M33 => "-Wa,-defsym,LATER=1",
        }
    }
    fn isa(&self) -> &'static str {
        match self.core {
            Core::M0Plus => "cortex-m0plus",
            Core::M3 => "cortex-m3",
            Core::M4F => "cortex-m4",
            Core::M33 => "cortex-m33",
        }
    }
}
const M4: Chip = Chip { core: Core::M4F, target: "thumbv7em-none-eabihf", cpu: "cortex-m4" };
const M0: Chip = Chip { core: Core::M0Plus, target: "thumbv6m-none-eabi", cpu: "cortex-m0" };
const M3: Chip = Chip { core: Core::M3, target: "thumbv7m-none-eabi", cpu: "cortex-m3" };
const M33: Chip = Chip { core: Core::M33, target: "thumbv8m.main-none-eabihf", cpu: "cortex-m33" };

/// An instruction as it is written, the first half in the upper bits of a long one.
#[derive(Clone, Copy)]
struct Raw {
    bits: u32,
    long: bool,
}

impl Raw {
    fn bytes(self) -> Vec<u8> {
        let halves = if self.long { vec![(self.bits >> 16) as u16, self.bits as u16] } else { vec![self.bits as u16] };
        halves.into_iter().flat_map(u16::to_le_bytes).collect()
    }
}

fn long(bits: u32) -> Raw {
    Raw { bits, long: true }
}
fn short(bits: u32) -> Raw {
    Raw { bits, long: false }
}

struct Writer<'a> {
    chip: &'a Chip,
    random: Random,
    code: Vec<u8>,
}

impl Writer<'_> {
    fn at(&self) -> u32 {
        CODE + self.code.len() as u32
    }
    fn put(&mut self, raw: Raw) {
        self.code.extend(raw.bytes());
    }
    fn decoded(&self, raw: Raw, at: u32, state: u8) -> Option<Insn> {
        decode(self.chip.core, &raw.bytes(), at, state).map(|d| d.0)
    }

    /// Puts a value into a register, by way of a low one if there is no other.
    fn set(&mut self, r: Reg, v: u32) {
        let low = if r == 13 || (r > 7 && self.chip.core == Core::M0Plus) { 7 } else { r };
        if self.chip.core != Core::M0Plus {
            for (op, v) in [(0xf240_0000, v & 0xffff), (0xf2c0_0000, v >> 16)] {
                let (imm4, i, imm3, imm8) = (v >> 12, v >> 11 & 1, v >> 8 & 7, v & 0xff);
                self.put(long(op | i << 26 | imm4 << 16 | imm3 << 12 | u32::from(low) << 8 | imm8));
            }
        } else {
            if !self.at().is_multiple_of(4) {
                self.put(short(0xbf00));
            }
            // LDR from behind the branch that jumps over the word.
            self.put(short(0x4800 | u32::from(low) << 8));
            self.put(short(0xe001));
            self.code.extend(v.to_le_bytes());
        }
        if low != r {
            self.put(short(0x4600 | u32::from(r >> 3) << 7 | u32::from(low) << 3 | u32::from(r & 7)));
        }
    }

    fn set_single(&mut self, s: Single, v: u32) {
        self.set(0, v);
        self.put(long(0xee00_0a10 | u32::from(s >> 1) << 16 | u32::from(s & 1) << 7));
    }

    /// A number at which something changes, or any.
    fn number(&mut self) -> u32 {
        let any = self.random.next();
        match self.random.below(8) {
            0 => *self.random.pick(&[0, 1, 2, 31, 32, 33, 255, 256, 0x7fff, 0x8000, 0xffff, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, !0]),
            1 => any & 0xff,
            2 => any & 0x3f,
            // Halves and bytes at their ends
            3 => [any, any >> 7].iter().fold(0, |v, n| v << 16 | [0, 1, 0x7fff, 0x8000, 0x8001, 0xffff, 0xfffe, 0x4000][(n & 7) as usize]),
            4 => (0..4).fold(0, |v, i| v << 8 | [0, 1, 0x7f, 0x80, 0x81, 0xff, 0x40, 0xc0][(any >> (3 * i) & 7) as usize]),
            _ => any,
        }
    }

    fn float_number(&mut self) -> u32 {
        let any = self.random.next();
        let sign = any & 0x8000_0000;
        match self.random.below(8) {
            0 => {
                let edges = [
                    0,
                    1,
                    0x007f_ffff,
                    0x0080_0000,
                    0x3f80_0000,
                    0x3f7f_ffff,
                    0x3f80_0001,
                    0x7f7f_ffff,
                    0x7f80_0000,
                    0x7fc0_0000,
                    0x7f80_0001,
                    0x7fc1_2345,
                    0x7fa0_0000,
                    0x3f00_0000,
                    0x3fc0_0000,
                    0x4020_0000,
                    0x4f00_0000,
                    0x4eff_ffff,
                    0x4f80_0000,
                    0x4f7f_ffff,
                    0x477f_f000,
                    0x477f_efff,
                    0x3380_0000,
                    0x3300_0000,
                    0x3300_0001,
                    0x387f_c000,
                    0x387f_e000,
                ];
                sign | *self.random.pick(&edges)
            }
            // Around 1, with few bits, so that sums cancel and halves appear
            1 | 2 => sign | (0x3e00_0000 + (any & 7) * 0x80_0000) | any >> 8 & 0x0070_0000,
            3 | 4 => sign | (0x3a00_0000 + (any >> 23 & 31) * 0x80_0000) | any & 0x007f_ffff,
            // Halves of 16 bits
            5 => any & 0x8fff_8fff | [0x0000_7c00, 0x7c00_0000, 0x3c00_3c00, 0][(any >> 12 & 3) as usize],
            6 => self.number(),
            _ => any,
        }
    }

    fn address(&mut self, whole: u32) -> u32 {
        (DATA + 256 + self.random.below(512)) & !(whole - 1)
    }

    /// The registers an access needs. None if it is not for this program.
    fn needs(&mut self, insn: &Insn) -> Option<Vec<(Reg, u32)>> {
        let small = self.chip.core == Core::M0Plus;
        let base = |n: Reg, v: u32| (n != 15).then(|| vec![(n, v)]);
        match *insn {
            Insn::Load { size, t, at, .. } | Insn::Store { size, t, at, .. } => {
                if t == 15 {
                    return None;
                }
                self.at_needs(&at, if small || at.n == 13 { size.bytes().max(if at.n == 13 { 4 } else { 1 }) } else { 1 })
            }
            Insn::LoadLiteral { t: 15, .. } => None,
            Insn::LoadDual { at, .. } | Insn::StoreDual { at, .. } => self.at_needs(&at, 4),
            Insn::LoadMany { n, registers, down, .. } | Insn::StoreMany { n, registers, down, .. } => {
                let total = 4 * registers.count_ones();
                let at = self.address(4);
                if registers >> 15 != 0 { None } else { base(n, if down { at + total } else { at }) }
            }
            Insn::FloatLoad { n, plus, .. } | Insn::FloatStore { n, plus, .. } => {
                let at = self.address(4).wrapping_add_signed(-plus);
                base(n, at)
            }
            Insn::FloatLoadMany { what, n, down, .. } | Insn::FloatStoreMany { what, n, down, .. } => {
                let at = self.address(4);
                base(n, if down { at + 4 * u32::from(what.count) } else { at })
            }
            // These choose the way, stand in ways.s, or belong to the model of the core.
            Insn::Branch { .. } | Insn::Call { .. } | Insn::Bx { .. } | Insn::Blx { .. } | Insn::Table { .. } | Insn::Cbz { .. } => None,
            Insn::It { .. } | Insn::Svc(_) | Insn::Bkpt(_) | Insn::Udf(_) | Insn::Cps { .. } | Insn::Mrs { .. } | Insn::Msr { .. } => None,
            Insn::Coprocessor(_) | Insn::TestTarget { .. } => None,
            Insn::LoadExclusive { .. } | Insn::StoreExclusive { .. } | Insn::ClearExclusive => None,
            Insn::LoadOrdered { size, n, .. } | Insn::StoreOrdered { size, n, .. } => {
                let at = self.address(size.bytes());
                base(n, at)
            }
            Insn::Hint(Hint::Wfe | Hint::Wfi | Hint::Sev) => None,
            // QEMU collects exceptions in FPSCR and we do not.
            Insn::Vmsr { .. } => None,
            Insn::Vmrs { t } if t != 15 => None,
            Insn::Data { d: 15, .. } => None,
            _ => Some(Vec::new()),
        }
    }

    fn at_needs(&mut self, at: &At, whole: u32) -> Option<Vec<(Reg, u32)>> {
        if at.n == 15 {
            return None;
        }
        let address = self.address(whole);
        match at.offset {
            Offset::Imm(by) if at.n == 13 && by % 4 != 0 => None,
            Offset::Imm(by) => Some(vec![(at.n, if at.before { address.wrapping_add_signed(-by) } else { address })]),
            Offset::Reg(m, shift) if m != at.n => {
                let by = self.random.below(64) & !(whole - 1);
                Some(vec![(at.n, address.wrapping_sub(by << shift)), (m, by)])
            }
            Offset::Reg(..) => None,
        }
    }

    /// One of the kinds, with what it needs before it.
    fn one(&mut self, kinds: &[Vec<Raw>]) {
        let kind = self.random.below(kinds.len() as u32) as usize;
        let raw = *self.random.pick(&kinds[kind]);
        let conditional = self.chip.core != Core::M0Plus && self.random.below(6) == 0;
        // The state of an IT for one instruction.
        let state = if conditional { (self.random.below(14) << 4 | 8) as u8 } else { 0 };
        let Some(insn) = self.decoded(raw, self.at(), state) else { return };
        let Some(mut needs) = self.needs(&insn) else { return };
        // SP goes through r7, which may be needed itself.
        needs.sort_by_key(|n| std::cmp::Reverse(n.0));
        if needs.iter().any(|n| n.0 == 7) && needs.iter().any(|n| n.0 > 7) {
            needs.sort_by_key(|n| n.0 == 7);
        }
        if needs.is_empty() {
            let length = raw.bytes().len() as u32;
            let mut read: Vec<ops::Reg> =
                lower::lower(self.chip.core, &insn, length, self.at(), state).ops.iter().flat_map(Op::reads).collect();
            // The floating-point ones first, they go through r0.
            read.sort_by_key(|r| std::cmp::Reverse(if *r == 13 { 31 } else { *r }));
            read.dedup();
            for r in read.into_iter().filter(|r| *r < ops::FLAG) {
                if self.random.below(3) == 0 {
                    continue;
                }
                if r >= ops::FLOAT {
                    let v = self.float_number();
                    self.set_single(r - ops::FLOAT, v);
                } else {
                    let v = self.number();
                    self.set(r, v);
                }
            }
        }
        for (r, v) in needs {
            self.set(r, v);
        }
        if conditional {
            self.put(short(0xbf00 | u32::from(state)));
        }
        // A literal of another place is another instruction, but only by its address.
        self.put(raw);
    }

    /// A branch over a few NOPs.
    fn branch(&mut self) {
        let (by, condition) = (self.random.below(7), self.random.below(14));
        match self.random.below(4) {
            0 if self.chip.core != Core::M0Plus => {
                self.put(long(0xf000_8000 | condition << 22 | by));
                (0..by).for_each(|_| self.put(short(0xbf00)));
                return;
            }
            1 if self.chip.core != Core::M0Plus => {
                let (not, n) = (self.random.below(2), self.random.below(8));
                self.put(short(0xb100 | not << 11 | by << 3 | n));
            }
            _ => self.put(short(0xd000 | condition << 8 | by)),
        }
        (0..by + 1).for_each(|_| self.put(short(0xbf00)));
    }

    /// Two to four instructions behind one IT, with else.
    fn block(&mut self, kinds: &[Vec<Raw>]) {
        let mask = 1 + self.random.below(15);
        let first = self.random.below(14);
        self.put(short(0xbf00 | first << 4 | mask));
        let mut state = (first << 4 | mask) as u8;
        while state != 0 {
            let kind = self.random.below(kinds.len() as u32) as usize;
            let raw = *self.random.pick(&kinds[kind]);
            let Some(insn) = self.decoded(raw, self.at(), state) else { continue };
            if self.needs(&insn).is_some_and(|n| n.is_empty()) {
                self.put(raw);
                state = nihilo_native::thumb::advanced(state);
            }
        }
    }
}

/// Encodings by what they are apart from numbers.
fn kinds(core: Core, random: &mut Random) -> Vec<Vec<Raw>> {
    let mut kinds: BTreeMap<String, Vec<Raw>> = BTreeMap::new();
    let shorts = (0..0xe800).map(short);
    let longs: Vec<Raw> = (0..1_500_000).map(|_| long(0xe800_0000 | random.next())).filter(|r| r.bits >> 27 != 0x1c).collect();
    // What is rare among all numbers: VCVT, VSQRT and the like, products, parallel additions
    let kinds_of = if core == Core::M33 { 4 } else { 3 };
    let rare: Vec<Raw> = (0..400_000)
        .map(|i| {
            let any = random.next();
            let later = 0xfe00_0a00 | any & 0x00ff_f0ef;
            long([0xeeb0_0a00 | any & 0x007f_f0ff, 0xfa80_f000 | any & 0x007f_0fff, 0xfb00_0000 | any & 0x00ff_ffff, later][i % kinds_of])
        })
        .collect();
    for raw in shorts.chain(longs).chain(rare) {
        let Some((insn, _)) = decode(core, &raw.bytes(), CODE, 0) else { continue };
        let name: String = format!("{insn:?}").chars().filter(|c| !c.is_ascii_digit()).collect();
        let list = kinds.entry(name).or_default();
        if list.len() < 400 {
            list.push(raw);
        }
    }
    kinds.into_values().collect()
}

/// An ELF file with the code and the data at their addresses and nothing else.
fn elf(code: &[u8], data: &[u8], entry: u32) -> Vec<u8> {
    let half = |v: &[u16]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let word = |v: &[u32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut out = vec![0x7f, b'E', b'L', b'F', 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    out.extend(half(&[2, 40]));
    out.extend(word(&[1, entry | 1, 52, 0, 0x0500_0200]));
    out.extend(half(&[52, 32, 2, 0, 0, 0]));
    let (first, second) = (0x1000, 0x1000 + (code.len() as u32).next_multiple_of(0x1000));
    for (from, at, bytes, flags) in [(first, CODE, code.len() as u32, 5), (second, DATA, data.len() as u32, 6)] {
        out.extend(word(&[1, from, at, at, bytes, bytes, flags, 0x1000]));
    }
    out.resize(first as usize, 0);
    out.extend(code);
    out.resize(second as usize, 0);
    out.extend(data);
    out
}

/// The registers before each instruction, and the conditions left of an IT.
fn states(log: &str) -> Vec<(State, u8)> {
    let hex = |v: &str| u32::from_str_radix(v, 16).unwrap();
    let mut out: Vec<(State, u8)> = Vec::new();
    for line in log.lines() {
        if line.starts_with("Trace ") {
            out.push(([0; WORDS], 0));
            continue;
        }
        let Some((state, it)) = out.last_mut() else { continue };
        if let Some(v) = line.strip_prefix("FPSCR: ") {
            state[FPSCR] = hex(v);
        }
        for word in line.split_whitespace() {
            let Some((name, v)) = word.split_once('=') else { continue };
            if name == "XPSR" {
                let v = hex(v);
                (0..5).for_each(|i| state[FLAGS + i] = v >> (31 - i) & 1);
                state[FLAGS + 5] = v >> 16 & 15;
                *it = (v >> 25 & 3 | v >> 8 & 0xfc) as u8;
            } else if let Some(r) = name.strip_prefix('R') {
                state[r.parse::<usize>().unwrap()] = hex(v);
            } else if let Some(s) = name.strip_prefix('s') {
                state[SINGLES + s.parse::<usize>().unwrap()] = hex(v);
            }
        }
    }
    out
}

fn value(v: Value) -> String {
    match v {
        Value::Const(v) => format!("{v:#x}u"),
        Value::Reg(r @ 0..32) => format!("m.x[{r}]"),
        Value::Reg(r @ ops::FLOAT..ops::FLAG) => format!("m.s[{}]", r - ops::FLOAT),
        Value::Reg(r @ ops::FLAG..TEMP) => format!("m.f[{}]", r - ops::FLAG),
        Value::Reg(r) => format!("t[{}]", r - TEMP),
    }
}

fn tested(test: ops::Test, a: Value, b: Value) -> String {
    let (a, b) = (value(a), value(b));
    match test {
        ops::Test::Eq => format!("{a} == {b}"),
        ops::Test::Ne => format!("{a} != {b}"),
        ops::Test::Lt => format!("(int32_t){a} < (int32_t){b}"),
        ops::Test::Ge => format!("(int32_t){a} >= (int32_t){b}"),
        ops::Test::Ltu => format!("{a} < {b}"),
        ops::Test::Geu => format!("{a} >= {b}"),
    }
}

fn condition(c: &Condition) -> String {
    use ops::Flags::*;
    let flags = match c {
        Condition::Test(t, a, b) => return tested(*t, *a, *b),
        Condition::Flags(f) => f,
    };
    match flags {
        Eq => "z",
        Ne => "!z",
        Hs => "c",
        Lo => "!c",
        Mi => "n",
        Pl => "!n",
        Vs => "v",
        Vc => "!v",
        Hi => "c && !z",
        Ls => "!c || z",
        Ge => "n == v",
        Lt => "n != v",
        Gt => "!z && n == v",
        Le => "z || n != v",
    }
    .replace('n', "m.f[0]")
    .replace('z', "m.f[1]")
    .replace('c', "m.f[2]")
    .replace('v', "m.f[3]")
}

/// The operations as C, one after the other, without a thought about speed.
fn c(at: u32, inst: &ops::Inst) -> String {
    let mut out =
        format!("static void at_{at:x}(void) {{\n uint32_t t[{TEMPS}] = {{0}};\n (void)t;\n uint32_t next = {:#x}u;\n", at + inst.length);
    let mut open = 0;
    for op in &inst.ops {
        let line = match op {
            Op::Set { to, from } => format!("{} = {};", value(Value::Reg(*to)), value(*from)),
            Op::Math { to, math, a, b } => {
                let (a, b) = (value(*a), value(*b));
                let v = match math {
                    ops::Math::Add => format!("{a} + {b}"),
                    ops::Math::Sub => format!("{a} - {b}"),
                    ops::Math::And => format!("{a} & {b}"),
                    ops::Math::Or => format!("{a} | {b}"),
                    ops::Math::Xor => format!("{a} ^ {b}"),
                    ops::Math::Sll => format!("{a} << ({b} & 31)"),
                    ops::Math::Srl => format!("{a} >> ({b} & 31)"),
                    ops::Math::Sra => format!("(uint32_t)((int32_t){a} >> ({b} & 31))"),
                    ops::Math::Mul => format!("{a} * {b}"),
                    ops::Math::Mulh => format!("(uint32_t)(((int64_t)(int32_t){a} * (int32_t){b}) >> 32)"),
                    ops::Math::Mulhsu => format!("(uint32_t)(((int64_t)(int32_t){a} * (int64_t){b}) >> 32)"),
                    ops::Math::Mulhu => format!("(uint32_t)(((uint64_t){a} * {b}) >> 32)"),
                    ops::Math::Div => format!("!{b} ? ~0u : {b} == ~0u ? 0u - {a} : (uint32_t)((int32_t){a} / (int32_t){b})"),
                    ops::Math::Divu => format!("{b} ? {a} / {b} : ~0u"),
                    ops::Math::Rem | ops::Math::Remu => panic!("no Arm core leaves a remainder"),
                };
                format!("{} = {v};", value(Value::Reg(*to)))
            }
            Op::Test { to, test, a, b } => format!("{} = {};", value(Value::Reg(*to)), tested(*test, *a, *b)),
            Op::Compare { a, b } => {
                let (a, b) = (value(*a), value(*b));
                format!(
                    "{{ uint32_t a = {a}, b = {b}, r = a - b; m.f[0] = r >> 31; m.f[1] = !r; m.f[2] = a >= b; m.f[3] = ((a ^ b) & (a ^ r)) >> 31; }}"
                )
            }
            Op::Choose { to, when, yes, no } => {
                format!("{} = {} ? {} : {};", value(Value::Reg(*to)), condition(when), value(*yes), value(*no))
            }
            Op::Pure { to, name, of: [a, b, c] } => {
                format!("{} = {name}({}, {}, {});", value(Value::Reg(*to)), value(*a), value(*b), value(*c))
            }
            Op::Load { to, bytes, signed, at, aligned } => {
                let at = format!("{} + {:#x}u", value(at.base), at.plus as u32);
                format!("{} = load({at}, {bytes}, {}, {});", value(Value::Reg(*to)), u8::from(*signed), u8::from(*aligned))
            }
            Op::Store { from, bytes, at, aligned } => {
                format!("store({} + {:#x}u, {}, {bytes}, {});", value(at.base), at.plus as u32, value(*from), u8::from(*aligned))
            }
            // Nobody sets the trap here.
            Op::Divisor(_) | Op::Limit(_) => String::new(),
            Op::Zeros { .. } => panic!("no core by Arm says so: {op:?}"),
            Op::When(c) => {
                open += 1;
                format!("if ({}) {{", condition(c))
            }
            Op::Jump { to, .. } => format!("next = {};", value(*to)),
            Op::Special { number, .. } => format!("bad(\"special register\", {number});"),
            Op::Event { arg, .. } => format!("bad(\"event\", {});", value(*arg)),
        };
        let _ = writeln!(out, " {line}");
    }
    out + &" }\n".repeat(open) + " m.pc = next;\n}\n"
}

/// `rounds` programs of `size` instructions each.
fn compare(chip: &Chip, name: &str, seed: u64, size: usize) {
    let Some(qemu) = referee(&["qemu-arm"]) else { return };
    let Some(objcopy) = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"]) else { return };
    let dir = directory(name);
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();

    // The part written by hand, which is linked to stand behind the numbers in front.
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/thumb/ways.s");
    let small = chip.symbol();
    let shift = format!("-Wl,-Ttext={:#x}", CODE as usize + AROUND);
    let (cpu, target) = (format!("-mcpu={}", chip.cpu), format!("--target={}", chip.target));
    let options = [&target, &cpu, small, "-nostdlib", "-fuse-ld=lld", &shift, "-Wl,-e,0", source, "-o"];
    run(&clang(), &[&options[..], &[&path("ways.elf")]].concat());
    run(&objcopy, &["-O", "binary", "--only-section=.text", &path("ways.elf"), &path("ways.bin")]);

    let mut random = Random(seed);
    let kinds = kinds(chip.core, &mut random);
    let mut w = Writer { chip, random, code: Vec::new() };
    let noise = |w: &mut Writer, bytes: usize| (0..bytes / 4).flat_map(|_| w.float_number().to_le_bytes()).collect::<Vec<u8>>();
    w.code = noise(&mut w, AROUND);
    let entry = w.at();
    w.code.extend(std::fs::read(path("ways.bin")).unwrap());
    let end = AROUND + 4 * size;
    while w.code.len() < end {
        match w.random.below(20) {
            0 => w.branch(),
            1 if chip.core != Core::M0Plus => w.block(&kinds),
            _ => w.one(&kinds),
        }
    }
    // Everything that was stored passes through the registers, then exit(0).
    w.set(0, DATA);
    (0..DATA_SIZE / 16).for_each(|_| w.put(short(0xc81e)));
    [0x2000, 0x2701, 0xdf00].into_iter().for_each(|i| w.put(short(i)));
    if !w.code.len().is_multiple_of(4) {
        w.put(short(0xbf00));
    }
    let after = noise(&mut w, AROUND);
    w.code.extend(after);
    let data = noise(&mut w, DATA_SIZE as usize);
    let code = w.code;
    std::fs::write(path("code.bin"), &code).unwrap();
    std::fs::write(path("data.bin"), &data).unwrap();
    std::fs::write(path("program.elf"), elf(&code, &data, entry)).unwrap();

    // QEMU wants a program that may be run and otherwise ends without a word.
    std::fs::set_permissions(path("program.elf"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut theirs = Command::new(qemu);
    theirs.args(["-cpu", chip.cpu, "-one-insn-per-tb", "-d", "cpu,fpu,exec,nochain", "-D", &path("log"), &path("program.elf")]);
    let theirs = limited(&mut theirs, 120);
    assert!(theirs.status.success(), "{name}: {} {}", theirs.status, String::from_utf8_lossy(&theirs.stderr));
    let states = states(&std::fs::read_to_string(path("log")).unwrap());
    std::fs::remove_file(path("log")).unwrap();

    // All that ran, by address.
    let mut insts: BTreeMap<u32, (ops::Inst, u8)> = BTreeMap::new();
    for (i, (state, it)) in states[..states.len() - 1].iter().enumerate() {
        let at = state[PC];
        let (inst, before) = insts.entry(at).or_insert_with(|| {
            let bytes = &code[(at - CODE) as usize..];
            let inst = chip.core.decode(bytes, at, *it).unwrap_or_else(|| panic!("{name}: nothing at {at:#x}: {:x?}", &bytes[..4]));
            inst.check().unwrap_or_else(|why| panic!("{name}: {inst:x?}: {why}"));
            let float = decode(chip.core, bytes, at, *it).unwrap().0.is_float();
            assert_eq!(inst.floats(), float, "{name}: {inst:x?}");
            (inst, *it)
        });
        assert_eq!(before, it, "{name}: the conditions at {at:#x}");
        if states[i + 1].0[PC] == at + inst.length {
            assert_eq!(inst.context, states[i + 1].1, "{name}: the conditions behind {at:#x}");
        }
    }
    // In several files, which clang takes at the same time.
    let numbers = format!(
        "#define CODE_BASE {CODE:#x}u\n#define CODE_SIZE {}u\n#define DATA_BASE {DATA:#x}u\n#define DATA_SIZE {DATA_SIZE}u\n\
         #define STACK_BASE {:#x}u\n#define STACK_SIZE 1024u\n",
        code.len(),
        states[0].0[13] - 512
    );
    let part = insts.len().div_ceil(4);
    let all: Vec<_> = insts.iter().collect();
    let mut files = Vec::new();
    for (i, part) in all.chunks(part).enumerate() {
        let mut text = format!("{numbers}#include \"steps.c\"\n");
        part.iter().for_each(|(at, (inst, _))| text += &c(**at, inst).replace("static void", "void"));
        std::fs::write(path(&format!("part-{i}.c")), text).unwrap();
        files.push(format!("part-{i}"));
    }
    let mut text = format!("{numbers}#define MAIN\n#include \"steps.c\"\n");
    insts.keys().for_each(|at| text += &format!("void at_{at:x}(void);\n"));
    text += "void (*const steps[CODE_SIZE / 2])(void) = {\n";
    insts.keys().for_each(|at| text += &format!("[{}] = at_{at:x},\n", (at - CODE) / 2));
    std::fs::write(path("main.c"), text + "};\n").unwrap();
    files.push("main".into());
    let include = [concat!("-I", env!("CARGO_MANIFEST_DIR"), "/rt"), concat!("-I", env!("CARGO_MANIFEST_DIR"), "/tests/thumb")];
    std::thread::scope(|s| {
        for f in &files {
            let (from, to) = (path(&format!("{f}.c")), path(&format!("{f}.o")));
            s.spawn(move || {
                run(
                    &clang(),
                    &["-std=c11", "-O1", "-ffp-contract=off", "-fno-strict-aliasing", include[0], include[1], "-c", &from, "-o", &to],
                )
            });
        }
    });
    let objects: Vec<String> = files.iter().map(|f| path(&format!("{f}.o"))).collect();
    let mut link: Vec<&str> = objects.iter().map(String::as_str).collect();
    let exe = path("steps");
    link.extend(["-lm", "-o", &exe]);
    run(&clang(), &link);

    let first: Vec<u8> = states[0].0.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(path("first.bin"), first).unwrap();
    let ours = limited(Command::new(exe).args(["first.bin", "code.bin", "data.bin", "ours.bin"].map(path)), 60);
    let words: Vec<u32> = std::fs::read(path("ours.bin")).unwrap().as_chunks().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
    let mut differ = Vec::new();
    for (i, ((theirs, it), ours)) in states.iter().zip(words.as_chunks::<WORDS>().0).enumerate() {
        let same = |w: usize| match w {
            MONITOR => true,
            // Not the exceptions that have happened, bits 0 to 4 and 7.
            FPSCR => theirs[w] & 0xffff_ff60 == ours[w] & 0xffff_ff60,
            _ => theirs[w] == ours[w],
        };
        if let Some(w) = (0..WORDS).find(|w| !same(*w)) {
            let (before, conditions) = &states[i.max(1) - 1];
            let at = before[PC];
            let bytes = &code[(at - CODE) as usize..];
            let insn = decode(chip.core, bytes, at, *conditions).unwrap().0;
            differ.push(format!("{at:#x} {insn:x?}: word {w} is {:#x} and not {:#x}, {it:#x}\nbefore: {before:x?}", ours[w], theirs[w]));
            break;
        }
    }
    let said = String::from_utf8_lossy(&ours.stderr);
    assert!(differ.is_empty() && ours.status.success(), "{name}, seed {seed}: {}{said}", differ.concat());
    assert_eq!(words.len() / WORDS, states.len(), "{name}: steps");
    println!("{name}: {} kinds, {} steps, {} different instructions", kinds.len(), states.len(), insts.len());
}

#[test]
fn small_core() {
    compare(&M0, "steps-m0", 1, 10_000);
}

#[test]
fn large_core() {
    compare(&M4, "steps-m4", 1, 20_000);
}

#[test]
fn large_core_without_float() {
    compare(&M3, "steps-m3", 1, 20_000);
}

#[test]
fn later_core() {
    compare(&M33, "steps-m33", 1, 20_000);
}

/// `SEEDS=5..50` takes others.
#[test]
#[ignore = "takes minutes"]
fn campaign() {
    let seeds = std::env::var("SEEDS").unwrap_or("2..12".into());
    let (from, to) = seeds.split_once("..").expect("a range");
    for seed in from.parse::<u64>().unwrap()..to.parse().unwrap() {
        compare(&M4, "steps-campaign-m4", seed, 40_000);
        compare(&M33, "steps-campaign-m33", seed, 40_000);
        compare(&M3, "steps-campaign-m3", seed, 40_000);
        compare(&M0, "steps-campaign-m0", seed, 10_000);
    }
}
