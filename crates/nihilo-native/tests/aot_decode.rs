//! The decoder against the disassembler of LLVM.

mod cpu;

use cpu::{Random, clang, directory, referee, run};
use nihilo_native::rv32::{Csr, Isa, Kind, Math, Op, TABLE, decode};
use std::collections::BTreeSet;

/// What `llvm-objdump` says about instructions that lie one after the other from
/// address 0 on. None where it knows none.
fn disassembled(objdump: &str, name: &str, code: &[Vec<u8>]) -> Vec<Option<String>> {
    let dir = directory(name);
    let (source, object) = (dir.join("code.s"), dir.join("code.o"));
    let bytes = |c: &Vec<u8>| c.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",");
    std::fs::write(&source, code.iter().map(|c| format!(".byte {}\n", bytes(c))).collect::<String>()).unwrap();
    let (source, object) = (source.to_str().unwrap(), object.to_str().unwrap());
    let target = ["--target=riscv32-unknown-none-elf", "-march=rv32imc_zicsr_zifencei", "-mabi=ilp32"];
    run(&clang(), &[&target[..], &["-c", source, "-o", object]].concat());
    let out = run(objdump, &["-d", "-M", "no-aliases,numeric", "--no-show-raw-insn", object]);
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<Option<String>> = text
        .lines()
        .filter_map(|l| l.trim().split_once(": ").filter(|(at, _)| u32::from_str_radix(at, 16).is_ok()))
        .map(|(_, said)| Some(said.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| s != "<unknown>"))
        .collect();
    assert_eq!(lines.len(), code.len());
    lines
}

/// Removes ` <.text+0x74>` behind an address and rewrites a 2-byte instruction as
/// the 4-byte one the manual gives for it.
fn spelled_out(said: &str) -> String {
    let said = said.split(" <").next().unwrap();
    let Some(short) = said.strip_prefix("c.") else { return said.into() };
    let (name, rest) = short.split_once(' ').unwrap_or((short, ""));
    let (a, b) = rest.split_once(", ").unwrap_or((rest, ""));
    match name {
        "nop" => format!("addi x0, x0, {}", if a.is_empty() { "0x0" } else { a }),
        "addi" | "addi16sp" | "slli" | "srli" | "srai" | "andi" => format!("{} {a}, {a}, {b}", name.trim_end_matches("16sp")),
        "slli64" | "srli64" | "srai64" => format!("{} {a}, {a}, 0x0", &name[..4]),
        "sub" | "xor" | "or" | "and" | "add" => format!("{name} {a}, {a}, {b}"),
        "addi4spn" => format!("addi {a}, {b}"),
        "li" => format!("addi {a}, x0, {b}"),
        "mv" => format!("add {a}, x0, {b}"),
        // Here the upper 20 bits come with a sign.
        "lui" => match b.strip_prefix("-0x") {
            Some(digits) => format!("lui {a}, {:#x}", 0x100000 - u32::from_str_radix(digits, 16).unwrap()),
            None => format!("lui {a}, {b}"),
        },
        "lw" | "sw" | "lwsp" | "swsp" => format!("{} {a}, {b}", &name[..2]),
        "j" => format!("jal x0, {a}"),
        "jal" => format!("jal x1, {a}"),
        "jr" => format!("jalr x0, 0x0({a})"),
        "jalr" => format!("jalr x1, 0x0({a})"),
        "beqz" => format!("beq {a}, x0, {b}"),
        "bnez" => format!("bne {a}, x0, {b}"),
        "ebreak" => "ebreak".into(),
        _ => panic!("{said}"),
    }
}

/// The instruction at address `at` in the words of `llvm-objdump`.
fn text(op: &Op, at: u32) -> String {
    let hex = |v: i32| if v < 0 { format!("-{:#x}", v.unsigned_abs()) } else { format!("{v:#x}") };
    let (rd, rs1, rs2) = (format!("x{}", op.rd), format!("x{}", op.rs1), format!("x{}", op.rs2));
    let (upper, target) = (op.imm as u32 >> 12, at.wrapping_add(op.imm as u32));
    let name = |k: &dyn std::fmt::Debug| format!("{k:?}").to_lowercase();
    let letter = |c| match c {
        Csr::Write => "w",
        Csr::Set => "s",
        Csr::Clear => "c",
    };
    match op.kind {
        Kind::Lui | Kind::Auipc => format!("{} {rd}, {upper:#x}", name(&op.kind)),
        Kind::Jal => format!("jal {rd}, {target:#x}"),
        Kind::Jalr => format!("jalr {rd}, {}({rs1})", hex(op.imm)),
        Kind::Branch(t) => format!("b{} {rs1}, {rs2}, {target:#x}", name(&t)),
        Kind::Load { bytes, signed } => {
            let sign = if signed || bytes == 4 { "" } else { "u" };
            format!("l{}{sign} {rd}, {}({rs1})", ["b", "h", "", "w"][bytes as usize - 1], hex(op.imm))
        }
        Kind::Store { bytes } => format!("s{} {rs2}, {}({rs1})", ["b", "h", "", "w"][bytes as usize - 1], hex(op.imm)),
        Kind::MathImm(Math::Sltu) => format!("sltiu {rd}, {rs1}, {}", hex(op.imm)),
        Kind::MathImm(m) => format!("{}i {rd}, {rs1}, {}", name(&m), hex(op.imm)),
        Kind::Math(m) => format!("{} {rd}, {rs1}, {rs2}", name(&m)),
        Kind::Csr(c) => format!("csrr{} {rd}, {rs1}", letter(c)),
        Kind::CsrImm(c) => format!("csrr{}i {rd}, {:#x}", letter(c), op.rs1),
        Kind::Fence | Kind::Ecall | Kind::Ebreak | Kind::Mret | Kind::Wfi => name(&op.kind),
    }
}

/// Whether a chip with the letters `isa` has what LLVM read for one with I, M and
/// C. Asked about E, LLVM 18 prints registers left over from earlier attempts.
fn exists(isa: Isa, said: &str) -> bool {
    let words: Vec<&str> = said.split([' ', ',', '(', ')']).collect();
    let high = |w: &&str| w.strip_prefix('x').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| n >= isa.registers());
    let multiplies = ["mul", "div", "rem"].iter().any(|m| words[0].starts_with(m));
    !words.iter().any(high) && (isa.multiply || !multiplies) && (isa.compressed || !words[0].starts_with("c."))
}

const CHIPS: [&str; 2] = ["rv32imc_zicsr_zifencei", "rv32ec"];

#[test]
fn every_short_instruction() {
    let Some(objdump) = referee(&["llvm-objdump", "llvm-objdump-18"]) else { return };
    let code: Vec<Vec<u8>> = (0..=u16::MAX).filter(|h| h & 3 != 3).map(|h| h.to_le_bytes().to_vec()).collect();
    let said = disassembled(&objdump, "aot-short", &code);
    for isa in CHIPS.map(|c| Isa::parse(c).unwrap()) {
        let mut known = 0;
        for (i, (code, said)) in code.iter().zip(&said).enumerate() {
            let half = u16::from_le_bytes([code[0], code[1]]);
            // Printed all the same: 0000, which is no instruction by definition,
            // shifts by 32 and more, c.lui by 0.
            let reserved = |s: &str| {
                let shift = ["c.slli", "c.srli", "c.srai"].iter().any(|n| s.starts_with(n));
                half == 0 || shift && half & 0x1000 != 0 || s.starts_with("c.lui") && s.ends_with(" 0x0")
            };
            let theirs = said.as_ref().filter(|s| !reserved(s) && exists(isa, s)).map(|s| spelled_out(s));
            let ours = decode(code, isa).map(|op| text(&op, 2 * i as u32));
            assert_eq!(ours, theirs, "{isa:?} {half:04x}");
            known += usize::from(ours.is_some());
        }
        assert!(known > 20000, "{known}");
    }
}

/// All combinations of the bits that choose an instruction, with everything else
/// at random.
#[test]
fn long_instructions() {
    let Some(objdump) = referee(&["llvm-objdump", "llvm-objdump-18"]) else { return };
    let mut random = Random(1);
    let mut code: Vec<u32> = (0..1 << 12).map(|n| 0x73 | n << 20).collect();
    for chosen in 0..1u32 << 15 {
        let fixed = 3 | (chosen & 31) << 2 | (chosen >> 5 & 7) << 12 | (chosen >> 8) << 25;
        for limit in [31, 31, 15, 15] {
            let mut register = |low| (random.next() & limit) << low;
            code.push(fixed | register(7) | register(15) | register(20));
        }
    }
    // Longer instructions than 4 bytes would throw the disassembler off.
    let code: Vec<Vec<u8>> = code.into_iter().filter(|w| w & 0x1f != 0x1f).map(|w| w.to_le_bytes().to_vec()).collect();
    let said = disassembled(&objdump, "aot-long", &code);
    for isa in CHIPS.map(|c| Isa::parse(c).unwrap()) {
        let mut known = BTreeSet::new();
        for (i, (code, said)) in code.iter().zip(&said).enumerate() {
            let word = u32::from_le_bytes(code[..].try_into().unwrap());
            let op = decode(code, isa);
            let said = said.as_ref().map(|s| s.split(" <").next().unwrap());
            let theirs = match said {
                // Fields that are to be ignored.
                _ if word & 0x7f == 0x0f && word >> 12 & 7 < 2 => Some("fence".to_string()),
                Some(s) if !exists(isa, s) => None,
                // Reserved: shifts by 32 and more.
                Some(_) if word & 0x7f == 0x13 && word >> 12 & 3 == 1 && word >> 25 & 1 == 1 => None,
                // There is only machine mode.
                Some("sret" | "uret" | "dret" | "mnret" | "wrs.nto" | "wrs.sto" | "unimp") => None,
                Some(s) if ["sfence", "hfence", "sinval", "hinval"].iter().any(|n| s.starts_with(n)) => None,
                // The name of the control register is between the other two.
                Some(s) if s.starts_with("csrr") => {
                    assert_eq!(op.unwrap().imm as u32, word >> 20);
                    let parts: Vec<&str> = s.split(", ").collect();
                    Some(format!("{}, {}", parts[0], parts[2]))
                }
                other => other.map(str::to_string),
            };
            assert_eq!(op.map(|op| text(&op, 4 * i as u32)), theirs, "{isa:?} {word:08x}");
            known.extend(op.map(|op| format!("{:?}", op.kind)));
        }
        let kinds = TABLE.iter().map(|p| p.kind).filter(|k| isa.multiply || !matches!(k, Kind::Math(m) if *m as u8 >= Math::Mul as u8));
        for k in kinds {
            assert!(known.contains(&format!("{k:?}")), "{k:?} was never tried");
        }
    }
}
