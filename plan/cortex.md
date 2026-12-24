# Arm core (`cortex`)

Cortex-M0+ and M4F, later M33 or M7 if there is time. Two sessions write models of STM32 meanwhile and
need to know how a chip talks to its core.

1. **Within the first hour** `rt/nh_cortex.h`: how a chip raises and clears an interrupt line, how the
   private peripherals (NVIC, SysTick, SCB, DWT counter) are read and written, what a reset does. Then its
   body: priorities, nesting, tail chaining, stacking with floating-point registers (lazy, too),
   EXC_RETURN, faults that say what the firmware did. Judge: `qemu-system-arm`, machines `mps2-an386` (M4)
   and `microbit` (M0).
2. **Decoder** `native/src/thumb.rs`: v6-M, v7E-M, FPv4-SP; compared with `llvm-objdump-18` over every
   halfword and a great many words.
3. **Lowering** to the operations of `ops.rs` as soon as `cpu` has pushed its types. Flags as values that
   the C compiler removes when nobody reads them; IT blocks as guards; LDM, STM, PUSH and POP with one
   cost; unaligned access where the core allows it.
   Judge: `qemu-arm -cpu cortex-m0|cortex-m4 -one-insn-per-tb -d cpu,fpu,exec,nochain`, registers and
   flags after every instruction, long random programs.
4. **Firmware**: targets for thumbv6m and thumbv7em hard float in `firmware.rs`, the names `__aeabi_*` that
   clang calls, `sqrtf` and `fmaf` as instructions, start-up and linker script shared by a family of chips
   (a directory that several parts use), flash and RAM images with sections in tightly coupled RAM.
5. Costs of instructions from Arm's manuals.
6. A finished image that somebody else built: vector table, no symbols, code in RAM.

First program on an STM32G431 by midnight: blink, serial port, SysTick.

Facts: `plan/facts/chips.md`, sections 5, 7, 8 and 9.
