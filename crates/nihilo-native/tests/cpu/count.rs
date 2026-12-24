//! Counts cycles without any code of Nihilo: QEMU says which instructions run,
//! llvm-objdump what they are, and the costs are those of the table in
//! `nh_cpu.h`.

use super::run;
use nihilo_ir::MemoryCache;
use std::collections::BTreeMap;
use std::path::Path;

pub struct Listing(BTreeMap<u32, (u32, String)>);

/// Length and name of the instructions of an ELF file.
pub fn listing(objdump: &str, elf: &Path) -> Listing {
    let out = run(objdump, &["-d", "-M", "no-aliases", elf.to_str().unwrap()]);
    let mut found = BTreeMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        // "   10000: 17 81 ff 1f  \tauipc\tsp, 0x1fff8"
        let Some((at, rest)) = line.split_once(':') else { continue };
        let (Ok(at), Some((bytes, text))) = (u32::from_str_radix(at.trim(), 16), rest.split_once('\t')) else { continue };
        let name = text.split_whitespace().next().unwrap_or_default().to_string();
        found.insert(at, (bytes.split_whitespace().count() as u32, name));
    }
    Listing(found)
}

/// The lines of a cache by the rule of its sets, each with the last used at the end.
pub struct Cache {
    pub shape: MemoryCache,
    /// Cycles for a line that is not there.
    pub fill: u64,
}

impl Cache {
    fn fetch(&self, sets: &mut [Vec<u32>], line: u32) -> u64 {
        let set = line as usize % sets.len();
        let there = sets[set].iter().position(|l| *l == line);
        there.map(|i| sets[set].remove(i));
        sets[set].push(line);
        if sets[set].len() > self.shape.ways as usize {
            sets[set].remove(0);
        }
        if there.is_some() { 0 } else { self.fill }
    }
}

/// Cycles from reset to each `ecall`, given the addresses of all instructions in
/// the order in which they run.
pub fn cycles(listing: &Listing, trace: &[u32], wait: u64, cache: Option<&Cache>) -> Vec<u64> {
    const ACCESSES: &[&str] = &["lb", "lbu", "lh", "lhu", "lw", "sb", "sh", "sw", "c.lw", "c.lwsp", "c.sw", "c.swsp"];
    const JUMPS: &[&str] = &["jal", "jalr", "c.j", "c.jal", "c.jr", "c.jalr"];
    const BRANCHES: &[&str] = &["beq", "bne", "blt", "bge", "bltu", "bgeu", "c.beqz", "c.bnez"];
    let mut total = 0;
    let mut sets = cache.map_or(Vec::new(), |c| vec![Vec::new(); (c.shape.bytes / c.shape.line / c.shape.ways) as usize]);
    let mut calls = Vec::new();
    for (i, at) in trace.iter().enumerate() {
        let (length, name) = listing.0.get(at).unwrap_or_else(|| panic!("nothing at {at:x}"));
        let name = name.as_str();
        // RAM has no wait states.
        let wait = if *at >= 0x2000_0000 { 0 } else { wait };
        if let Some(cache) = cache.filter(|_| *at < 0x2000_0000) {
            let (first, last) = (at / cache.shape.line, (at + length - 1) / cache.shape.line);
            total += (first..=last).map(|l| cache.fetch(&mut sets, l)).sum::<u64>();
        }
        if name == "ecall" {
            calls.push(total);
        }
        let taken = BRANCHES.contains(&name) && trace.get(i + 1) != Some(&(at + length));
        total += 1 + if *length == 4 { wait } else { 0 };
        total += u64::from(ACCESSES.contains(&name));
        total += if taken || JUMPS.contains(&name) { 2 + wait } else { 0 };
    }
    calls
}

/// Addresses from the log of `qemu-riscv32 -one-insn-per-tb -d exec,nochain`.
pub fn trace(log: &str) -> Vec<u32> {
    // "Trace 0: 0x7fe4d4a00100 [00000000/0000000000010000/04018078/00000201]"
    let field = |line: &str| line.split('/').nth(1).and_then(|a| u32::from_str_radix(a, 16).ok());
    log.lines().filter(|l| l.starts_with("Trace")).filter_map(field).collect()
}
