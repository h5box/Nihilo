//! What a Cortex-M4 takes for an instruction depends on the one behind it: Arm DDI 0439C, 3.3.2,
//! "Load/store timings".

use super::Core;
use super::insn::{At, Insn, Long, Offset, Reg};
use crate::ops::{Class, Costs, Inst, InstructionSet};

/// Registers that a load or store makes its address of. None for another instruction.
fn address(insn: &Insn) -> Option<[Option<Reg>; 2]> {
    let of = |at: &At| match at.offset {
        Offset::Reg(m, _) => [Some(at.n), Some(m)],
        Offset::Imm(_) => [Some(at.n), None],
    };
    Some(match insn {
        Insn::Load { at, .. } | Insn::Store { at, .. } | Insn::LoadDual { at, .. } | Insn::StoreDual { at, .. } => of(at),
        Insn::LoadMany { n, .. }
        | Insn::StoreMany { n, .. }
        | Insn::LoadExclusive { n, .. }
        | Insn::StoreExclusive { n, .. }
        | Insn::FloatLoad { n, .. }
        | Insn::FloatStore { n, .. }
        | Insn::FloatLoadMany { n, .. }
        | Insn::FloatStoreMany { n, .. } => [Some(*n), None],
        Insn::LoadLiteral { .. } | Insn::LoadDualLiteral { .. } | Insn::FloatLoadLiteral { .. } => [None, None],
        _ => return None,
    })
}

/// A store that takes one cycle, whatever is before it: the data follow while the next one runs.
fn passes(insn: &Insn) -> bool {
    matches!(insn, Insn::Store { at: At { offset: Offset::Imm(_), before: true, back: false, .. }, .. })
}

/// Overlaps with a load right before it.
fn overlaps(insn: &Insn) -> bool {
    use Insn::*;
    matches!(insn, Load { .. } | LoadLiteral { .. } | Store { .. } | LoadExclusive { .. } | StoreExclusive { .. }) && !passes(insn)
}

/// What the Cortex-M3 takes for a product of 64 bits, by Arm DDI 0337, 18.2: 3 to 5 cycles, and 4 to 7 with a sum. It ends
/// early for small numbers, and by which rule is not said, so this is the most.
fn slow_product(core: Core, insn: &Insn) -> Option<u32> {
    match insn {
        Insn::Long { what: Long::Smull | Long::Umull, .. } if core == Core::M3 => Some(5),
        Insn::Long { .. } if core == Core::M3 => Some(7),
        _ => None,
    }
}

/// The class of `insn`, which was made into `inst`, in front of `next`. What the pair takes more or
/// less than its two instructions is counted for the first one, wherever the second is reached from.
///
/// Not counted: what the manual calls possible only, a cycle for a load relative to PC, and what
/// depends on the address, one or two cycles for an access that is not aligned.
pub fn class(core: Core, insn: &Insn, inst: &Inst, next: Option<&Insn>) -> Class {
    use Insn::*;
    let costs = core.costs();
    let slow = slow_product(core, insn);
    let own = slow.unwrap_or(costs.of(inst.class));
    if matches!(insn, Table { .. }) || (matches!(insn, Load { .. } | LoadLiteral { .. }) && inst.jump().is_some()) {
        // The pipeline takes all three cycles to fill, and a table one more for the sum.
        let adds = u32::from(matches!(insn, Table { .. }));
        return Class::Cycles((own + adds + 3 - costs.jump) as u8);
    }
    let used = next.and_then(address);
    let feeds = |r: Reg| used.is_some_and(|used| used.contains(&Some(r)));
    let less = match insn {
        Store { .. } if passes(insn) => own - 1,
        Load { t, .. } | LoadLiteral { t, .. } | LoadExclusive { t, .. } => u32::from(next.is_some_and(overlaps) && !feeds(*t)),
        StoreExclusive { d, .. } => u32::from(next.is_some_and(overlaps) && !feeds(*d)),
        _ => 0,
    };
    let computes = matches!(inst.class, Class::Simple | Class::Multiply | Class::MultiplyLong | Class::Divide);
    let results = || inst.ops.iter().flat_map(|op| op.writes());
    let more = u32::from(computes && inst.falls() && results().any(|r| r < 16 && feeds(r)));
    if less == 0 && more == 0 && slow.is_none() { inst.class } else { Class::Cycles((own + more - less) as u8) }
}

/// The class of `insn` on a Cortex-M0+, where a few take another time than their kind: RP2040 datasheet, table 82.
pub fn small_class(costs: &Costs, insn: &Insn, inst: &Inst) -> Class {
    match insn {
        Insn::Call { .. } => Class::Cycles((3 - costs.jump) as u8),
        // The return; without it one cycle and one for each register, and two for it.
        Insn::LoadMany { .. } if inst.jump().is_some() => Class::Cycles((costs.of(inst.class) + 2 - costs.jump) as u8),
        Insn::Cps { .. } => Class::Simple,
        _ => inst.class,
    }
}

#[cfg(test)]
mod tests {
    use crate::ops::InstructionSet;
    use crate::thumb::Core;

    /// Without wait states.
    fn cycles(core: Core, code: &[u16]) -> u32 {
        let bytes: Vec<u8> = code.iter().flat_map(|half| half.to_le_bytes()).collect();
        let (mut at, mut context, mut sum) = (0, 0, 0);
        while at < bytes.len() {
            let inst = core.decode(&bytes[at..], at as u32, context).unwrap();
            sum += core.costs().of(inst.class) + if inst.jump().is_some() { core.costs().jump } else { 0 };
            (at, context) = (at + inst.length as usize, inst.context);
        }
        sum
    }

    /// The examples of the manual, and one for each of its rules.
    #[test]
    fn loads_and_stores_overlap() {
        for (code, takes, what) in [
            (&[0x6808, 0x6811][..], 3, "ldr r0,[r1]; ldr r1,[r2]"),
            (&[0x5888, 0x6158], 3, "ldr r0,[r1,r2]; str r0,[r3,#20]"),
            (&[0x5888, 0x5099], 3, "ldr r0,[r1,r2]; str r1,[r3,r2]"),
            (&[0x5948, 0x6811, 0x685a], 4, "ldr r0,[r1,r5]; ldr r1,[r2]; ldr r2,[r3,#4]"),
            (&[0x6808, 0x6801], 4, "ldr r0,[r1]; ldr r1,[r0]"),
            (&[0x6001], 1, "str r1,[r0]"),
            (&[0x5081], 2, "str r1,[r0,r2]"),
            (&[0x5081, 0x6808], 4, "str r1,[r0,r2]; ldr r0,[r1]"),
            (&[0x3104, 0x6808], 4, "adds r1,#4; ldr r0,[r1]"),
            (&[0x3104, 0x6813], 3, "adds r1,#4; ldr r3,[r2]"),
            (&[0x6813, 0xe9d2, 0x0100, 0x6813], 7, "ldr r3,[r2]; ldrd r0,r1,[r2]; ldr r3,[r2]"),
            (&[0x6813, 0xca0b], 6, "ldr r3,[r2]; ldmia r2!,{r0,r1,r3}"),
            (&[0xe851, 0x0f00, 0xe841, 0x0200, 0x6808], 4, "ldrex r0,[r1]; strex r2,r0,[r1]; ldr r0,[r1]"),
            (&[0xf8d0, 0xf000], 5, "ldr pc,[r0]"),
            (&[0xe8d0, 0xf001], 6, "tbb [r0,r1]"),
        ] {
            assert_eq!(cycles(Core::M4F, code), takes, "{what}");
        }
        // Arm DDI 0484C, 3.3, says nothing of the kind about the smaller core.
        assert_eq!(cycles(Core::M0Plus, &[0x6808, 0x6811]), 4);
        assert_eq!(cycles(Core::M0Plus, &[0x3104, 0x6001]), 3);
    }

    /// RP2040 datasheet, table 82, which is Arm DDI 0484C, 3.3.
    #[test]
    fn the_table_of_the_smaller_core() {
        for (code, takes, what) in [
            (&[0x434b][..], 1, "muls r3,r1"),
            (&[0x4687], 2, "mov pc,r0"),
            (&[0xe000], 2, "b"),
            (&[0xd000], 2, "beq, taken"),
            (&[0xf000, 0xf800], 3, "bl"),
            (&[0x4770], 2, "bx lr"),
            (&[0x4780], 2, "blx r0"),
            (&[0x6808], 2, "ldr r0,[r1]"),
            (&[0xc80e], 4, "ldm r0!,{r1-r3}"),
            (&[0xb440], 2, "push {r6}"),
            (&[0xb540], 3, "push {r6,lr}"),
            (&[0xbc40], 2, "pop {r6}"),
            (&[0xbd40], 5, "pop {r6,pc}"),
            (&[0xbd00], 4, "pop {pc}"),
            (&[0xb672], 1, "cpsid i"),
            (&[0xb662], 1, "cpsie i"),
            (&[0xf3ef, 0x8310], 3, "mrs r3,primask"),
            (&[0xf383, 0x8810], 3, "msr primask,r3"),
            (&[0xf3bf, 0x8f4f], 3, "dsb"),
            (&[0xf3bf, 0x8f6f], 3, "isb"),
            (&[0xbf40], 1, "sev"),
        ] {
            assert_eq!(cycles(Core::M0Plus, code), takes, "{what}");
        }
    }
}
