//! Counts cycles without any code of Nihilo: QEMU says which instructions run,
//! llvm-objdump what they are, and the costs are those of the table in
//! `nh_cpu.h`.

use super::run;
use nihilo_ir::{CoreCycles, MemoryCache};
use std::collections::BTreeMap;
use std::path::Path;

pub struct Listing(BTreeMap<u32, (u32, String, String)>);

/// Length, name and operands of the instructions of an ELF file.
pub fn listing(objdump: &str, elf: &Path) -> Listing {
    let out = run(objdump, &["-d", "-M", "no-aliases", elf.to_str().unwrap()]);
    let mut found = BTreeMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        // "   10000: 17 81 ff 1f  \tauipc\tsp, 0x1fff8"
        let Some((at, rest)) = line.split_once(':') else { continue };
        let (Ok(at), Some((bytes, text))) = (u32::from_str_radix(at.trim(), 16), rest.split_once('\t')) else { continue };
        let (name, operands) = text.trim().split_once(char::is_whitespace).unwrap_or((text.trim(), ""));
        found.insert(at, (bytes.split_whitespace().count() as u32, name.to_string(), operands.trim().to_string()));
    }
    Listing(found)
}

/// The lines of a cache by the rule of its sets, each with the one at the front that goes first.
struct Lines {
    shape: MemoryCache,
    sets: Vec<Vec<u32>>,
}

impl Lines {
    fn new(shape: MemoryCache) -> Lines {
        Lines { shape, sets: vec![Vec::new(); (shape.bytes / shape.line / shape.ways) as usize] }
    }
    /// How many lines have to come for these bytes.
    fn bring(&mut self, at: u32, bytes: u32) -> u64 {
        let mut missing = 0;
        for line in at / self.shape.line..=(at + bytes - 1) / self.shape.line {
            let count = self.sets.len();
            let set = &mut self.sets[line as usize % count];
            match set.iter().position(|l| *l == line) {
                Some(_) if self.shape.oldest => {}
                Some(i) => {
                    set.remove(i);
                    set.push(line);
                }
                None => {
                    missing += 1;
                    set.push(line);
                }
            }
            if set.len() > self.shape.ways as usize {
                set.remove(0);
            }
        }
        missing
    }
}

/// The caches of a chip, and the cycles for a line that is not there.
pub struct Caches {
    pub all: MemoryCache,
    /// If there is one of its own.
    pub data: Option<MemoryCache>,
    pub fill: u64,
}

/// An instruction that ran.
pub struct Ran {
    pub at: u32,
    /// The registers before it, if the log has them.
    registers: Vec<u32>,
}

const REGISTERS: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "s2", "s3", "s4", "s5",
    "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6",
];

impl Ran {
    fn register(&self, name: &str) -> u32 {
        self.registers[REGISTERS.iter().position(|r| *r == name).unwrap()]
    }
    /// The address in operands such as `a5, -0x4(a4)`.
    fn address(&self, operands: &str) -> u32 {
        let (by, base) = operands.rsplit(' ').next().and_then(|o| o.trim_end_matches(')').split_once('(')).expect("a load has an address");
        let (digits, minus) = (by.trim_start_matches('-'), by.starts_with('-'));
        let by = digits.strip_prefix("0x").map_or_else(|| digits.parse(), |d| u32::from_str_radix(d, 16)).unwrap();
        let base = self.register(base);
        if minus { base.wrapping_sub(by) } else { base.wrapping_add(by) }
    }
}

/// The registers in the operands of an instruction, and whether the first of them is written.
fn named<'a>(name: &str, operands: &'a str) -> (Vec<&'a str>, bool) {
    let all: Vec<&str> = operands.split([',', '(', ')']).map(str::trim).filter(|o| REGISTERS.contains(o)).collect();
    let writes = !["sb", "sh", "sw", "c.sw", "c.swsp", "c.jr", "c.jalr", "c.beqz", "c.bnez"].contains(&name) && !name.starts_with('b');
    (all, writes)
}

/// The registers that an instruction reads.
fn read_by<'a>(name: &str, operands: &'a str) -> Vec<&'a str> {
    let (mut all, writes) = named(name, operands);
    // The first may be read as well.
    let same = ["c.add", "c.addi", "c.sub", "c.and", "c.andi", "c.or", "c.xor", "c.slli", "c.srli", "c.srai", "c.addi16sp"];
    if writes && !same.contains(&name) && !all.is_empty() {
        all.remove(0);
    }
    all
}

/// Cycles from reset to each `ecall`, given the addresses of all instructions in
/// the order in which they run. `takes`: what the package says of the core.
pub fn cycles(listing: &Listing, trace: &[Ran], wait: u64, caches: Option<&Caches>, takes: &CoreCycles) -> Vec<u64> {
    const STORES: &[&str] = &["sb", "sh", "sw", "c.sw", "c.swsp"];
    const LOADS: &[(&str, u32)] = &[("lb", 1), ("lbu", 1), ("lh", 2), ("lhu", 2), ("lw", 4), ("c.lw", 4), ("c.lwsp", 4)];
    const JUMPS: &[&str] = &["jal", "jalr", "c.j", "c.jal", "c.jr", "c.jalr"];
    const BRANCHES: &[&str] = &["beq", "bne", "blt", "bge", "bltu", "bgeu", "c.beqz", "c.bnez"];
    let mut total = 0;
    let states = wait;
    let (mut lines, mut data) = (caches.map(|c| Lines::new(c.all)), caches.and_then(|c| c.data).map(Lines::new));
    let mut calls = Vec::new();
    for (i, ran) in trace.iter().enumerate() {
        let at = &ran.at;
        let (length, name, operands) = listing.0.get(at).unwrap_or_else(|| panic!("nothing at {at:x}"));
        let name = name.as_str();
        // RAM has no wait states.
        let wait = if *at >= 0x2000_0000 { 0 } else { wait };
        if let (Some(lines), Some(caches)) = (&mut lines, caches) {
            total += if *at < 0x2000_0000 { lines.bring(*at, *length) * caches.fill } else { 0 };
            if let Some((_, bytes)) = LOADS.iter().find(|(load, _)| *load == name) {
                let from = ran.address(operands);
                total += match from {
                    0x2000_0000.. => 0,
                    // Switched off, it leaves the wait states to each read.
                    _ if caches.fill == 0 => states,
                    _ => data.as_mut().unwrap_or(lines).bring(from, *bytes) * caches.fill,
                };
            }
        }
        let store = [("sb", 1), ("sh", 2), ("sw", 4), ("c.sw", 4), ("c.swsp", 4)];
        if let Some((_, bytes)) = LOADS.iter().chain(&store).find(|(access, _)| takes.unaligned > 0 && *access == name) {
            total += if ran.address(operands) % 4 + bytes > 4 { u64::from(takes.unaligned) } else { 0 };
        }
        if name == "ecall" {
            calls.push(total);
        }
        let taken = BRANCHES.contains(&name) && trace.get(i + 1).map(|next| next.at) != Some(at + length);
        let jumps = JUMPS.contains(&name);
        total += if *length == 4 { wait } else { 0 } + if taken || jumps { wait } else { 0 };
        if taken || jumps {
            let to = trace.get(i + 1).map_or(0, |next| next.at);
            let whole = to.is_multiple_of(4) || listing.0.get(&to).is_none_or(|(length, ..)| *length == 2);
            total += if whole { 0 } else { takes.across.into() };
        }
        // Straight on to a jump through the register that this one writes.
        if let (false, (all, true), Some((_, "jalr" | "c.jr" | "c.jalr", through))) =
            (taken || jumps, named(name, operands), listing.0.get(&(at + length)).map(|(l, n, o)| (l, n.as_str(), o)))
        {
            let into = all.first().filter(|into| **into != "zero");
            total += if into.is_some_and(|into| read_by("c.jr", through.split(',').next_back().unwrap()).contains(into)) {
                takes.jump_use.into()
            } else {
                0
            };
        }
        total += u64::from(match name {
            "fence" | "fence.i" => takes.fence,
            _ if taken => takes.branch,
            _ if jumps => takes.jump,
            _ if STORES.contains(&name) => takes.store,
            _ if LOADS.iter().any(|(load, _)| *load == name) => {
                let into = operands.split(',').next().unwrap();
                // A load does not jump, so what stands behind it runs next.
                let next = listing.0.get(&(at + length)).map(|(_, name, operands)| read_by(name, operands)).unwrap_or_default();
                takes.load + if into != "zero" && next.contains(&into) { takes.load_use } else { 0 }
            }
            "mulh" | "mulhsu" | "mulhu" => takes.multiply_high,
            "div" | "rem" | "divu" | "remu" if takes.divisor_zeros > 0 => {
                let divisor = ran.register(operands.rsplit(' ').next().unwrap());
                let amount = if name.ends_with('u') { divisor } else { (divisor as i32).unsigned_abs() };
                takes.divide + takes.divisor_zeros * amount.leading_zeros() as u8
            }
            "div" | "divu" | "rem" | "remu" => takes.divide,
            _ => 1,
        });
    }
    calls
}

/// From the log of `qemu-riscv32 -one-insn-per-tb -d exec,nochain`, with `cpu` for the registers.
pub fn trace(log: &str) -> Vec<Ran> {
    // "Trace 0: 0x7fe4d4a00100 [00000000/0000000000010000/04018078/00000201]"
    let field = |line: &str| line.split('/').nth(1).and_then(|a| u32::from_str_radix(a, 16).ok());
    let mut all: Vec<Ran> = Vec::new();
    for line in log.lines() {
        if line.starts_with("Trace") {
            all.extend(field(line).map(|at| Ran { at, registers: Vec::new() }));
        } else if let (Some(ran), true) = (all.last_mut(), line.starts_with(" x")) {
            // " x8/s0    20001000 x9/s1    00000000 x10/a0   0000002a x11/a1   00000000"
            let values = line.split_whitespace().skip(1).step_by(2);
            ran.registers.extend(values.map(|v| u32::from_str_radix(v, 16).unwrap()));
        }
    }
    all
}
