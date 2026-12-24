# Translator (`cpu`)

The critical path: everything Arm waits for the form between decoder and C.

1. **Within the first hour** push the types of `native/src/ops.rs`, contract C9, with comments, even
   before anything uses them: `cortex` writes its lowering against them.
2. **RISC-V through it**, no new features in the same step: all `aot_*` tests as they are, speed within
   3 % of today, the C that comes out may differ. Deliver within four hours.
3. **Memory** as a list of regions with aliases and kinds: flash behind a cache, tightly coupled RAM, RAM
   that is seen twice. Code that the firmware copied to RAM leaves the slow path: control loops live
   there. Tables grow with the code that is used, not with the flash (4 MiB on the C3).
4. **Costs** as data: per core a table, per region its wait states (four on the G4 at 170 MHz), a simple
   model of its cache that says on which side it errs.
5. **Any number of cores** in a device and in a machine; nothing global.
6. The interpreter for what was not translated reads the table that the translator made, for every
   instruction set. No second decoder in C.
7. **Speed**: a 170 MHz core has 3.5 times the instructions per second of today's; a control loop of 20 kHz
   that waits in between is what counts. Find where the time goes, with numbers, together with `runtime`
   and the solver.

Proof: every instruction equal to QEMU, `aot_qemu` and `aot_torture`; sanitizers; nothing that firmware
does makes the program crash.

Facts: `plan/facts/chips.md`, section 9, lists every place that takes RISC-V or one flash for granted.
