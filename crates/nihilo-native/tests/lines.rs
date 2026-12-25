//! From an address to a line of the sources, compared with what llvm-symbolizer says of the same file.

mod cpu;

use cpu::{firmware_for, mcu, referee};
use nihilo_native::firmware::Places;
use std::process::Command;

#[test]
fn every_instruction_has_the_line_that_llvm_names() {
    let Some(symbolizer) = referee(&["llvm-symbolizer", "llvm-symbolizer-18"]) else { return };
    for (isa, optimize) in [("rv32ec", "-Os"), ("rv32imc", "-O2"), ("cortex-m4", "-Os"), ("cortex-m0plus", "-O1")] {
        // The second one has instructions of RISC-V in it.
        let sources = [("programs.c", include_str!("cpu/programs.c")), ("others.c", include_str!("cpu/others.c"))];
        for source in sources.into_iter().take(if isa.starts_with("rv32") { 2 } else { 1 }) {
            let f = firmware_for(&mcu(isa), &[optimize, "-gline-tables-only", "-gdwarf-4"], &[source]);
            let places = Places::read(&std::fs::read(&f.elf).unwrap(), &[]).expect("a file of clang can be read");
            let all: Vec<u32> = (0..f.flash_bytes).step_by(2).map(|n| f.base + n).filter(|at| places.name(*at).is_some()).collect();
            assert!(all.len() > 500, "{}", all.len());
            let asked: Vec<String> = all.iter().map(|at| format!("{at:#x}")).collect();
            let out = Command::new(&symbolizer).arg(format!("--obj={}", f.elf.display())).args(&asked).output().unwrap();
            let said = String::from_utf8(out.stdout).unwrap();
            let theirs: Vec<Vec<&str>> = said.trim_end().split("\n\n").map(|x| x.lines().collect()).collect();
            assert_eq!(theirs.len(), all.len());
            let mut with_line = 0;
            for (at, frames) in all.iter().zip(theirs) {
                // What was inlined comes first, with its own line; the function that stands there last.
                let function = frames[frames.len() - 2];
                let place = frames[1].rsplit_once(':').unwrap().0;
                let place = place.rsplit_once('/').map_or(place, |(_, name)| name);
                let known = !place.starts_with("??") && !place.ends_with(":0");
                let wanted = if known { format!("in `{function}`, {place}") } else { format!("in `{function}`") };
                with_line += usize::from(known);
                assert_eq!(places.name(*at).unwrap(), wanted, "{at:#x} of {isa}: {frames:?}");
            }
            assert!(with_line > 500, "{with_line}");
        }
    }
}
