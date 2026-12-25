# Arm core (`cortex`)

Cortex-M0+, M4F and M33, later M7 if there is time. Two sessions write models of STM32 meanwhile and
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

## Cortex-M33

The core of STM32H5, U5, G5 and RP2350. Its instructions are compared with LLVM's disassembler and with
`qemu-arm -cpu cortex-m33`, its exceptions with the machine `mps2-an505`: 45 programs that let them nest and fail in random
order, and the limits of the stacks around every instruction that moves the pointer. A core without the Security
Extension returns from exceptions with other values; no machine of QEMU has one, so that stands on the manual alone. The first
chip with it is `registry/mcu/rp2350`, an RP2354A with 2 MiB of flash inside: one core, clocks, pins, UART, SPI, I2C, DMA, PWM, PIO, converter,
USB as a device, timers, watchdog, the regulator that feeds its core and all three coprocessors. docs/STATUS.md says what it
refuses. Programs built with the maker's SDK, unchanged, run on it (`tests/pico.rs`), its serial port over USB with TinyUSB
among them. All of hal.h with `hal_pulses()`, `hal_half.h`, `hal_spi.h`, `hal_store.h`, `hal_timer.h` and `hal_usb.h` pass the common suite of `tests/drivers.rs`. The coprocessor for redundancy is there, too, and `Rp2354aCore` wires the chip up: a board with it goes through `fab` without a finding. `Stm32f405Core` does the same for the STM32F405. What is missing of this chip that a program would look for is the second
core. `rt/nh_cpu.h` gives a part one core, whose registers begin its state, so that is a change to the contract with the runtime and the translated
code, and not one for the last day.

## The firmware of others, unchanged

ODrive v3 is a motor controller with an STM32F405, its firmware is under the MIT licence. On 24 December 2026 the file
of the release `fw-v0.5.6`, `ODriveFirmware_v3.6-56V.elf` (sha256 `1a02ec5ef8472d17a52b207f64cda804392343a7b98b9f317eb713588444d5b9`), ran on `registry/mcu/stm32f4`,
turned into `fw.bin` by `objcopy -O binary` and named under `firmware` in a `nihilo.toml`. Nothing of it is in the
repository. The board: the one of `registry/mcu/stm32f4/test/usb` without the lamp, 24 V over 18 kohm and 1 kohm at PA6.

| typed at the computer | the firmware says |
| --- | --- |
| (the plug goes in) | the computer finds `1209:0d32 ODrive 3.6 CDC Interface` |
| `i` | `Hardware version: 3.6-56V`, `Firmware version: 0.5.6`, a serial number |
| `r vbus_voltage` | `23.987036`, which is 1567 steps of the converter times 3.3 V x 19 / 4096 |
| `r config.brake_resistance`, `w ... 0.5`, `r ...` | `2.000000`, then `0.500000` |
| `r axis0.error` | `64`, the motor has failed: there is no gate driver yet |

The model notes that the firmware converts PA0 without analog mode: the manual nowhere forbids it (RM 8.3.12 says
only what that mode switches off).

With a DRV8301, bridges, a motor and an encoder on the board `axis0.error` is 0, and the firmware measures the motor and
turns it: docs/STATUS.md has the numbers next to those of the circuit, `crates/nihilo-native/tests/odrive.rs` does it
again. The gate driver may not start with more than 8.5 V at SH (SLOS719F), and its manual names nothing that pulls
SH down, so the board has 100 kohm at each phase. Still open: 4 mohm of the measured resistance.
