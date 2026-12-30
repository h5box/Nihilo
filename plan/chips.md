# The chips: where it stands on 29 December 2026, 05:00 UTC

All that is finished is in the main line, up to 66681adc2. On `claude/nihilo-cortex` there is nothing more but this page and `plan/queue.txt`.

**Not tried**
- The whole of `cargo test -p nihilo-native` at 66681adc2: the fifth machine had not begun it, and it was called off. Tried by themselves were `drivers`, `stm32`, all `aot_*`, `krc`, `moteus`.
- The whole of `--test dev` after 28e3da9a7: only its tests of a board on a cable.
- `examples/brain` through the whole of `fab`: called off, too. `check`, the scenarios and 355 attacks were run on 29 December, none of them damages a part.

**First, when it goes on**
1. `nihilo fab` for `examples/brain`, on a machine of its own. Its README still says that there is no package, and "22 %" for the board before the stop had its buffer.
2. A real board, once the owner has agreed: `examples/truth/rp2040-live`, then `stm32g431-live`. Both run in the RAM only.

**Known, and not begun**
- The flash of an STM32F103 cannot be written in the simulation: PM0075 has not been read. It is refused with its name (docs/LIMITS.md).
- `plan/findings.md`, "chips": three are left. Two of them, PMP and MPU, change what translated code does at each load and store.
- Changes to `nihilo-ir` or `rt/` make every kept answer of a simulation void: collect them, and hand them over at once.
