# Which microcontrollers next, in which order (long version)

State: 2026-12-24, repository at commit 6b81c3b (nothing changed there). "Tested" = run by me in
the scratch directory; "read" = seen in the linked source; "estimate" = mine; "from memory" =
not looked up. Prices and stock: JLCPCB parts library, queried 2026-12-24, USD at 1/10/100 pieces.

## 1. Decisions

1. Order, drop from the bottom: **STM32G431, ESP32-C3, STM32G474, STM32G031, STM32F103C8T6 (stretch)**.
2. ESP32-C3 and the Arm track start together at hour 0. The C3 waits for no translator work
   (rv32imc is already translated and tested); if sessions run short, G431 goes first.
3. One small intermediate form between decoder and C writer, made by ONE session first, with RISC-V as
   the only front end and the present `aot_*` tests as net. Peripheral models, HALs, Thumb decoder and
   Cortex-M core model start at once next to it.
4. C3 image: direct boot, no vendor bootloader, no ROM calls.
5. Radio: own packet interface with two back ends (vendor libraries on the chip, model in the simulation).
   In 30 hours: interface + simulated medium + C3 without proven radio.
6. Tool chain stays clang-18/lld-18. Referees: `qemu-arm` and `qemu-riscv32` per instruction,
   `qemu-system-arm` for exceptions, Renode's models as second opinion for blocks G0 and G4 share (section 8).

## 2. Chosen chips

| # | Chip | JLCPCB | Core, memory | Job |
|---|---|---|---|---|
| 1 | STM32G431CBT6 (LQFP-48) | [C529355](https://jlcpcb.com/partdetail/C529355): 5,821; 4.00/3.49/3.23. CBU6 [C529356](https://jlcpcb.com/partdetail/C529356): 4,091; 5.55/4.84/4.48. RBT6 [C431633](https://jlcpcb.com/partdetail/C431633): 2,013; 3.95/3.57/3.06 | Cortex-M4F 170 MHz, 128 KB flash, 16+6+10 KB RAM | brushless joint controller |
| 1b | STSPIN32G4 = the same chip + 75 V gate driver | [C7434864](https://jlcpcb.com/partdetail/C7434864): 800; 8.52/7.36/6.05 | as above | joint controller, fewer parts |
| 2 | ESP32-C3-MINI-1-N4 (module) | [C2838502](https://jlcpcb.com/partdetail/C2838502): 25,667; 3.11/2.75/2.20. WROOM-02 [C2934560](https://jlcpcb.com/partdetail/C2934560): 17,136; 3.03/2.64/2.17. Bare C3FH4 [C2858491](https://jlcpcb.com/partdetail/C2858491): 22,148; 2.18/1.90/1.49 | RV32IMC 160 MHz, 384+16 KB SRAM, 4 MB flash | radio node, sensors, gateway |
| 3 | STM32G474RBT3 (LQFP-64, 128 KB) | [C1235414](https://jlcpcb.com/partdetail/C1235414): 5,220; 4.03/3.60/3.34. 512 KB: RET6 [C521608](https://jlcpcb.com/partdetail/C521608): 2,298; 12.93/11.20/9.03. VET3 [C2970837](https://jlcpcb.com/partdetail/C2970837): 2,105; 8.46/7.30/5.99 | Cortex-M4F 170 MHz, 80+16+32 KB RAM, 3x FDCAN | main controller of an arm / small robot |
| 4 | STM32G031G8U6 (QFN-28) | [C432211](https://jlcpcb.com/partdetail/C432211): 23,447; 1.03/0.89/0.67. F8P6 [C529334](https://jlcpcb.com/partdetail/C529334): 4,008; 1.72/1.52/1.24 | Cortex-M0+ 64 MHz, 64 KB flash, 8 KB RAM | cheap leaf |
| 5 | STM32F103C8T6 (stretch) | [C8734](https://jlcpcb.com/partdetail/C8734), **Preferred**: 114,795; 1.44/1.25/1.11 | Cortex-M3 72 MHz, 64 KB flash, 20 KB RAM | general use, no $3 fee |

G0B1 (2x FDCAN): RBT6 [C5143679](https://jlcpcb.com/partdetail/C5143679) 732; 3.87/3.32/2.56, CBT6
[C2847904](https://jlcpcb.com/partdetail/C2847904) 1,304; 6.96/6.13/5.07. Costs about as much as a G431 and
is scarcer: take it only if it falls out of G031 + FDCAN.

No microcontroller is a Basic part. Preferred ones: STM32F103C8T6, STM32F030C8T6, STM32L151C8T6,
ATMEGA328P-AU, STM8S003F3P6, STM8S105K6. Extended parts cost $3 per type; Preferred ones are exempt with
Economic assembly: https://jlcpcb.com/help/article/pcb-assembly-faqs

Side finding: the only part number of our present chip package, CH32V003F4P6
([C5187096](https://jlcpcb.com/partdetail/C5187096), registry/mcu/ch32v003/package.nhl:135), had **382** pieces left.
F4U6 [C5299908](https://jlcpcb.com/partdetail/C5299908) has 5,304, J4M6 [C5346354](https://jlcpcb.com/partdetail/C5346354) 21,131.

### Why this order

- **G431 first.** Motor evidence: two motor timers, three op-amps, CORDIC, one FDCAN
  (https://www.st.com/en/microcontrollers-microprocessors/stm32g431cb.html); it is the controller inside STSPIN32G4
  (https://www.st.com/en/motor-drivers/stspin32g4.html); the open moteus drive uses an STM32G4 with 5 Mbit/s CAN-FD
  (https://github.com/mjbots/moteus); ST's note on humanoid hands puts STM32G4 nodes on CAN FD
  (https://www.st.com/resource/en/application_note/an6570-motor-control-architectures-for-dexterous-humanoid-robot-hands-stmicroelectronics.pdf).
- **C3 second** because its instruction set is done and its peripherals depend on nobody else's work; it shares no block
  with the others, so it is a separate track.
- **G474 third** because it is the same model as G431: ST's headers differ only in FLASH (56 of 65 fields equal) and EXTI
  (188 of 191). It brings three CAN FD controllers. That matters: OpenArm runs its joints at 1 kHz over CAN FD 1/5 Mbit/s
  (https://github.com/enactic/OpenArm). My calculation (bin/can.py, 11-bit identifiers, command + reply per joint):
  16-byte frames for 7 joints at 1 kHz fill **87-102 %** of one bus, 8-byte frames 69-79 %. Three buses make it about a third each.
- **G031 fourth**: v6-M is a subset of the Thumb decoder, and most blocks are the G4's.
- **F103 stretch**: its peripheral registers have the order of our CH32V003 models (compared ch32fun's header with
  stm32f103xb.h: GPIO, USART, I2C without TRISE, ADC, TIM, SPI, DMA channel, EXTI), but it has neither CAN FD nor an FPU.

### Rejected for now

| Chip | Stock; price | Why |
|---|---|---|
| STM32F405RGT6 / F407VGT6 | [222](https://jlcpcb.com/partdetail/C15742); 7.14/6.28/5.20 · [4,400](https://jlcpcb.com/partdetail/C12345); 5.08/4.38/3.56 | no CAN FD, older peripheral generation, dearer than G474RB; only advantage: mainline QEMU has an F405 machine |
| STM32H723VGT6 / H743ZIT6 | [1,488](https://jlcpcb.com/partdetail/C730142); 12.29/10.96/9.52 · [2,372](https://jlcpcb.com/partdetail/C114408); 9.68/8.46/6.93 | M7 with caches; compared with G431: SPI 3 of 53 fields equal, DMA 0 of 63, 71 FDCAN registers moved, new ADC/RCC/PWR/FLASH |
| RP2040 / RP2350A / RP2354A | [62,095](https://jlcpcb.com/partdetail/C2040); 1.08/0.99/0.85 · [5,126](https://jlcpcb.com/partdetail/C42411118); 1.31/1.23/1.16 · [3,128](https://jlcpcb.com/partdetail/C41378174); 1.24/1.22/1.19 | cheap and well documented, but two cores (our runtime has one per device), PIO, no CAN; no emulator to check against except an RFC |
| GD32F103C8T6 / GD32E230C8T6 / AT32F421 / AT32M412 | [13,209](https://jlcpcb.com/partdetail/C77994); 1.37/1.19/1.02 · [25,424](https://jlcpcb.com/partdetail/C380535); 0.62/0.51/0.44 · [2,857](https://jlcpcb.com/partdetail/C2827821); 0.77/0.61/0.45 · [1,111](https://jlcpcb.com/partdetail/C47090501); 1.14/0.93/0.82 | cheap, no referee, licences of their headers not checked. AT32M412 (CAN FD, M4F class) is worth a look later |
| nRF52840 | [33,686](https://jlcpcb.com/partdetail/C190794); 6.66/5.99/4.89 | no Wi-Fi, no CAN, dear. Its merit: the radio registers are public and open BLE controllers exist (from memory), Renode has a platform. Candidate if a verifiable BLE radio becomes important |
| STM32G5, STM32C5 | no stock of G5 seen; STM32C591RGT6 [1,891](https://jlcpcb.com/partdetail/C53358714); 4.15/3.56/3.21 | successors on Cortex-M33 (G5 in production since November 2026: https://www.cnx-software.com/2026/11/10/280-mhz-stmicro-stm32g5-cortex-m33-mixed-signal-mcu-targets-digital-power-and-motor-control-applications/ ); keep v8-M in mind for the decoder, no model now |

## 3. ESP32-C3

**What a bare-metal image needs**

- Documents: TRM v1.4 covers all digital peripherals, no radio chapter:
  https://documentation.espressif.com/esp32-c3_technical_reference_manual_en.pdf . SVD Apache-2.0, 37 peripherals, "still
  in-progress": https://github.com/espressif/svd . I found **no instruction timing table**.
- Direct boot (TRM chapter 7.2; https://github.com/espressif/esp32c3-direct-boot-example ): the first two words of the flash
  are 0xaedb041d, the ROM maps 4 MB to 0x42000000 (code) and 0x3C000000 (data) and jumps to offset 8. Chip revision 3 or later,
  no secure boot, eFuse EFUSE_DIS_DIRECT_BOOT not burned. No header, no second bootloader, no MMU code of our own.
  The other way is the vendor's image format, whose loader copies segments to SRAM only:
  https://docs.espressif.com/projects/esp-idf/en/v5.5.3/esp32c3/api-reference/system/app_image_format.html
- New silicon: revision v1.1 changed the addresses of ROM functions, and images built for the old ROM do not run on it
  (https://www.espressif.com/sites/default/files/advisory_downloads/ar2024-009_en.pdf ). So: **call no ROM function.**
- Watchdogs (TRM 12.2.2.4, 12.3): the timer-group-0 and the RTC watchdog run after a flash boot and have to be stopped or
  reconfigured; the super watchdog (about 1 s) is fed or set to feed itself.
- Clock: switch the CPU to the PLL through the system registers. Compact MIT example for clock and watchdogs:
  https://github.com/cpq/mdk (esp32c3/mdk.h). The vendor's own start-up (Apache-2.0):
  https://github.com/espressif/esp-idf/blob/master/components/bootloader_support/src/esp32c3/bootloader_esp32c3.c
- Memory: SRAM1 384 KB is seen twice (data 0x3FC80000, instructions 0x40380000), SRAM0 16 KB at 0x4037C000, RTC RAM 8 KB at
  0x50000000. Zero wait states in SRAM and on a cache hit; a miss costs a fetch from the serial flash.
- 22 GPIO with a matrix, 2 UART, 1 I2C, 1 general SPI, 6 LEDC channels, RMT, 2 ADC units, 1 TWAI (classic CAN, **not** CAN FD),
  USB-Serial-JTAG, no motor PWM.

**Referee**

- Espressif's QEMU fork has the C3: UART, interrupt matrix, flash + MMU, eFuse, GDMA, SYSTIMER, timer groups, TWAI, direct
  boot. It lacks GPIO matrix, I2C, general SPI, LEDC, RMT, USB, Wi-Fi, Bluetooth:
  https://github.com/espressif/esp-toolchain-docs/blob/main/qemu/README.md .
  Prebuilt: `esp-develop-9.2.2-20260417`, archive `qemu-riscv32-softmmu-esp_develop_9.2.2_20260417-x86_64-linux-gnu.tar.xz`,
  sha256 `547f03e04701a92cbb699f7f7d015adc1f5b5ef93cbb94c0dd9b7107e2d84e77`, per
  https://github.com/espressif/esp-idf/blob/master/tools/tools.json ; needs `-icount 3`
  (https://docs.zephyrproject.org/latest/boards/espressif/common/qemu.html ).
  **This session may not download it**: GitHub answers that access to espressif/qemu is not enabled for the session. Either the
  repository is attached to the session, or a CI runner fetches it. I did not look for a way round.
- Mainline QEMU has no C3 (https://raw.githubusercontent.com/qemu/qemu/master/hw/riscv/Kconfig ), Renode neither
  (https://github.com/renode/renode/tree/master/platforms/cpus ).

**Realistic in 30 hours**: C3 as a plain controller (GPIO matrix, UART, I2C, SPI + GDMA, LEDC, ADC, timers, watchdogs, interrupt
matrix, clock, USB-Serial-JTAG), direct-boot image and factory files with the module, packet interface with a simulated medium.
**Not realistic**: Wi-Fi or BLE proven on silicon (no emulator models the radio, there is no hardware here), emulation of the
802.11 MAC, radio certification.

## 4. Radio

- Libraries, Apache-2.0 (licence files read): https://github.com/espressif/esp32-wifi-lib ,
  https://github.com/espressif/esp-phy-lib , https://github.com/espressif/esp32c3-bt-lib ; packed for other systems in
  https://github.com/esp-rs/esp-wireless-drivers-3rdparty ; wrappers https://github.com/esp-rs/esp-wifi-sys .
- They need an OS layer of about 120 function pointers (tasks, semaphores, queues, timers, heap, settings, interrupts, PHY,
  coexistence): https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/include/esp_private/wifi_os_adapter.h .
  esp-radio likewise asks for an allocator and a preemptive scheduler:
  https://docs.espressif.com/projects/rust/esp-radio/1.0.0-rc.0/esp32c3/esp_radio/index.html
- Others: Wokwi runs the vendor's library and emulates from the 802.11 MAC up, with a virtual access point
  (https://docs.wokwi.com/guides/esp32-wifi ); it has no Bluetooth on any ESP32 (https://docs.wokwi.com/guides/esp32 ).
  Espressif's QEMU offers a virtual Ethernet instead; for BLE a cut at the HCI is suggested:
  https://github.com/espressif/qemu/issues/87

**Recommended**: a radio interface of our own above the vendor's API (Wi-Fi: join, Ethernet frames in and out; BLE: advertise, HCI
packets), one ELF for chip and simulation, two back ends. On the chip: vendor libraries + our OS layer + small scheduler. In the
simulation the translator replaces the bodies of a short list of back-end functions by calls to the chip model, so the
vendor's code never runs there; packets travel over a simulated medium between nodes and to the host. Everything above the
interface is then really simulated; what lies below is marked "not verified" in the report until a board has run it.

**Fallback with less risk**: a second module with the vendor's ready ESP-AT firmware, modelled as a part with a UART
(https://docs.espressif.com/projects/esp-at/en/latest/esp32c3/index.html ; source Apache-2.0: https://github.com/espressif/esp-at ;
the terms of the released binaries carry a disclaimer that I did not read).

## 5. What the Arm chips share

Fields with the same name and mask in ST's device headers (Apache-2.0:
https://github.com/STMicroelectronics/cmsis_device_g4 , https://github.com/STMicroelectronics/cmsis_device_g0 ), compared with bin/cmp.py:

| Block | G0 → G431 | G431 → G474 | G431 → H723 | F103 → G431 |
|---|---|---|---|---|
| GPIO | 177/177 | same | – | different |
| I2C | 84/84 | same | 83/84 | different |
| SPI | 53/53 | same | 3/53 | – |
| FDCAN (G0B1) | 160/160 | same, 3 instead of 1 | 73/160 | bxCAN |
| USART | 116/120 | same | 120/126 | different |
| TIM | 156/164 | same | 154/187 | 110/123 |
| DMA / DMAMUX | all 63 of G4 / 44 of 44 | same | 0/63 | 63/71, no DMAMUX |
| RTC, IWDG, WWDG, CRC, DAC | 123, 7, 6, 8, 48: all | same | – | – |
| ADC | 28/114 | same | 128/176 | different |
| EXTI | different | 188/191 | – | different |
| RCC, PWR, FLASH, SYSCFG | different | FLASH 56/65, rest same | different | different |

"–" = I have no number noted. The same picture in the peripheral version table (USART v4, I2C v2, SPI v3, GPIO v2, FDCAN v1 on both G0 and G4):
https://github.com/embassy-rs/stm32-data-generated

Documents and licences: reference manuals RM0440 (G4, Rev 9) and RM0444 (G0x1) download freely:
https://www.st.com/resource/en/reference_manual/rm0440-stm32g4-series-advanced-armbased-32bit-mcus-stmicroelectronics.pdf ,
https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf .
SVD with an Apache-2.0 mark: https://github.com/modm-io/cmsis-svd-stm32/blob/main/stm32g4/STM32G431.svd . Pin data BSD-3:
https://github.com/STMicroelectronics/STM32_open_pin_data . Errata: ES0431 (G431), ES0430 (G474), found, not read.
Cycle table of the Cortex-M4, for zero wait states: https://documentation-service.arm.com/static/5fce431be167456a35b36ade
(section "Instruction set summary"). For the M0+ I have not opened one.

G4 facts that shape the model (RM0440 Rev 9): CCM RAM at 0x10000000 is seen again behind SRAM2 (0x20005800 on G431, 0x20018000 on
G474) and DMA reaches it only there; the flash also appears at 0; 170 MHz needs **4** wait states (table 9); behind them sit a prefetch
and an instruction and a data cache (ART).

## 6. What each chip needs from HAL and model (C lines, my estimates)

Yardstick, counted: CH32V003 model 5,624 lines (timer 919, i2c 726, core 606, pins 526, adc 500, usart 372, clock 329,
power 298, watchdog 240, dma 204), HAL + start-up 1,151, tests 13,396. History: written between 12-23 05:38 and 12-24 03:24 UTC.

| Block | G431 | G474 adds | G031 adds | F103 adds | ESP32-C3 |
|---|---|---|---|---|---|
| Core, interrupts | Cortex-M 1.0-1.5k (NVIC, SysTick, SCB, stacking) | – | – | – | interrupt matrix 0.4k |
| Clocks, power, flash, cache | 0.7k | 0.1k | 0.8k with EXTI | 0.5k | 0.7k |
| GPIO, EXTI | 0.6k | – | see above | adapt CH32V003 | matrix + IO MUX 0.7k |
| Timers, PWM | 1.4k (motor timer: dead time, break, ADC trigger) | – | – | adapt | LEDC 0.5k, SYSTIMER + groups 0.5k |
| ADC | 0.9k | – | 0.5k | adapt | 0.4k |
| DMA | 0.4k with DMAMUX | – | – | adapt | GDMA 0.4k |
| I2C / SPI / UART | 0.7k / 0.4k / 0.6k | – | – | adapt / 0.4k / adapt | 0.6k / 0.4k / 0.5k |
| CAN | FDCAN 0.9k | 2 more instances | – (G0B1 has it) | bxCAN 0.6k | TWAI 0.5k |
| USB | device 0.8k + CDC 0.5k | – | – | – | USB-Serial-JTAG 0.3k |
| CORDIC, OPAMP/COMP/DAC | 0.75k | – | – | – | – |
| Watchdogs | 0.25k | – | – | adapt | 0.3k |
| **Model** | **about 10k** | **0.1-0.3k** | **1.3k** | **1.5-2k** | **about 6k** |
| HAL, start-up | 2-2.5k, shared by all STM32 | – | 0.3k | 0.3k | 1.5k + radio interface 0.8k |

Missing in `fw/hal.h` today: SPI, CAN, DMA (hide it), three-phase PWM with ADC in step, encoder, periodic callback, USB, storage in
flash, network. Order for robots: motor PWM + ADC, CAN FD, encoder/SPI, callback; then storage, USB, network.

## 7. Tool chain (tested here with small programs)

- clang-18 compiles thumbv6m, thumbv7m, thumbv7em hard float, thumbv8m.main hard float and rv32imc; lld-18 links them. No gcc and no
  compiler-rt needed. Ubuntu's libclang-rt-18 has no bare-metal Arm or RISC-V libraries.
- `fw/builtins.c` and `fw/softfloat.c` compile unchanged for all four new targets. What my probe still missed:

| Target | Missing |
|---|---|
| v6-M (M0+) | 34 names `__aeabi_*`: idiv, uidiv, idivmod, uidivmod, lmul, llsl, llsr, lasr, ldivmod, uldivmod, memcpy4, memclr4; 14 for float; 8 for double. Also `__atomic_fetch_add_4`, sqrtf, fmaf |
| v7E-M, v8-M hard float | 14 names: ldivmod, uldivmod, f2lz, l2f, d2f, d2iz, dadd, dcmplt, ddiv, dmul, f2d, i2d, memcpy4, memclr4. sqrtf and fmaf become instructions with `-fno-math-errno` and the compiler's builtin |
| rv32imc | `__atomic_fetch_add_4` (no A extension), sqrtf, fmaf |

  Nearly all are second names for routines we have. The four `*divmod` return two results in registers and need a few lines
  of assembler. `__aeabi_*` always use the soft-float calling convention, also in a hard-float program. The probe is not the full
  list of the Arm run-time ABI (more comparisons, memmove, memset variants).
- **Referees from Ubuntu 24.04 (QEMU 8.2.2)**, tested: `qemu-arm -cpu cortex-m0|m4|m7|m33 -one-insn-per-tb -d cpu,fpu,exec,nochain`
  runs Thumb programs and prints all registers and flags after each instruction, the scheme of `tests/aot_qemu.rs` today;
  `qemu-riscv32` does rv32imc already. Interrupts, NVIC and SysTick do not exist in user mode; there
  `qemu-system-arm -M mps2-an386` (M4), `mps2-an500` (M7), `olimex-stm32-h405` (F405) and `microbit` (M0) ran my images.
  The package qemu-system-arm is not installed here: CI needs it. No M0+ CPU type (cortex-m0 is the nearest), mps2-an505 (M33) not tested.

## 8. Referees for peripherals

- Mainline QEMU: STM32 only F100, F205, F405, L475, without GPIO, DMA, I2C, CAN on F4: https://www.qemu.org/docs/master/system/arm/stm32.html .
  RP2040 only as RFC: https://patchew.org/QEMU/20260705220320.90395-1-gilles.grimaud@univ-lille.fr/
- Renode (MIT) has stm32g0, stm32f103, stm32f4, stm32h7, nrf52840, but **no STM32G4**, RP2 or C3:
  https://github.com/renode/renode/tree/master/platforms/cpus . Its stm32g0 platform has fitting models for
  USART (STM32F7_USART), I2C (STM32F7_I2C), DMA (STM32G0DMA), ADC (STM32G0_ADC), timers and watchdog: the same driver test can
  run there and on our G0/G4 model. **Caution:** what it calls fdcan1/fdcan2 is Renode's old bxCAN model (CAN.STMCAN); EXTI and flash
  controller are those of the F4, RCC is a small Python stub, DMAMUX is missing. Renode's real FDCAN model (STM32_FDCAN.cs) is wired up only in
  its stm32l552 platform. So for CAN FD, and for a G4 in general, we would write a platform file of our own from Renode's models
  (not tried). Sources: https://github.com/renode/renode-infrastructure
- Nothing models the G4's ADC in step with the motor timer, op-amps, CORDIC (Renode's stm32c5a3 only has a tag for it).
  There the manual is the only judge until a board has run the tests.

## 9. Our translator

**What assumes RV32EC, RISC-V or the CH32V003** (paths below crates/nihilo-native)

| Place | Assumption |
|---|---|
| src/elf.rs:94, :99-115, :148 | machine 243, flags of RISC-V |
| src/rv32.rs | `Op` = one destination, two sources, no flags, no register lists |
| src/aot.rs:70 | `instruction_set()` knows only RISC-V |
| src/aot.rs:77-93, :162-174 | exactly one flash and one RAM |
| src/aot.rs:127 | code copied to RAM: every instruction a block of its own that checks its bits (slow path; ST recommends CCM RAM for control loops) |
| src/aot.rs:203 | table of 4 bytes per halfword of flash: 8 MiB for the C3's 4 MiB |
| src/aot/blocks.rs:54, :66-67, :70, :84, :211 | one cost table; AHEAD 64 cycles, WAITS 3; ecall/ebreak/mret/wfi; call = `rd != 0`; frame = x8 from x2 |
| src/aot/code.rs:255, :345, :356, :392, :452 | frames `[2, 8]`, single regions, C written straight from RISC-V kinds, CSRs |
| src/aot/calm.rs:64-66, src/aot/rounds.rs:108-142 | x2 is the stack; polling loops in RISC-V kinds |
| rt/nh_cpu.h:52, :111, :144; rt/cpu.c:57, :109 | x[32]; NH_WAIT_MAX 3 (**G4 needs 4**); "writing flash is not modelled"; stack = x[2] |
| rt/interp.c:52-92, :469 | second, hand-written RISC-V decoder in C |
| src/firmware.rs:278-281 | riscv32 target, ilp32(e) |
| src/firmware/packages.rs:54-55 | headers, linker script and start-up only from the chip's own package: no directory shared by several STM32 |
| src/board.rs:55, ../nihilo-check/src/commerce.rs:74 | C050: one microcontroller per device |
| ../nihilo-ir/src/part.rs:370-387, ../nihilo-lang/src/partdef.rs:1153-1185 | `mcu {}` has one `flash` and one `ram` |
| nodes (docs/LANGUAGE.md:284-298, docs/ARCHITECTURE.md:285-287) | all nodes run the same device; the only link is a serial chain |

**Structure**: yes, one intermediate form.

- Micro-operations between decoder and C writer: registers by number (r0-r15 or x0-x31, s0-s31), constants, load/store with size and
  sign, arithmetic, flag results as separate values N, Z, C, V, guard (condition), jump/call/return/event with a neutral name. One
  machine instruction = a list of them + length + cost class. `blocks`, `rounds`, `calm`, `code` see only this form.
- Each instruction set supplies: decoder → micro-operations; roles (stack, frame, link register); cost table per core as
  data; what call, return and exception return look like.
- Arm specials: N, Z, C, V as local variables, which clang removes where nobody reads them; IT blocks as guards; LDM/STM/PUSH/POP
  as sequences with one cost; unaligned access allowed on v7-M; EXC_RETURN values as jump targets; `bx lr`, `pop {pc}` as returns.
- Memory map as a list of regions with aliases (C3 and G4 both need it).
- No second Thumb decoder in C: the translator decodes every halfword of the image ahead of time into a table that the interpreter
  executes; unknown code in RAM is a fault. The RISC-V interpreter stays until the table replaces it.
- Shared Cortex-M core model in C (NVIC, SysTick, SCB, stacking incl. FP registers) used by all Arm chips.
- Sizes (estimates): the refactor touches aot.rs, aot/*.rs and rv32.rs (1,777 lines, counted) and the C side interp.c/.h, cpu.c, nh_cpu.h (1,574 lines); Thumb decoder and lowering with FP 3-4k lines.

## 11. Risks

1. The refactor (1) blocks everything Arm. Freeze its interface early; do not mix it with new features.
2. No referee for the G4's motor blocks; no hardware here. First real check: one G4 board and one C3 board, which only the owner can buy.
3. Speed: `boot` runs at 16x, `too-hot` at 1.4x real time today (docs/ARCHITECTURE.md:707). A 170 MHz core executes 3.5 times as many cycles per
   simulated second as a 48 MHz one; a 20 kHz control loop with the analog solver, times several joints, will be slower than real time
   (estimate). Code in RAM must leave the slow path (aot.rs:127).
4. A robot is several boards: without different firmware per node and a CAN bus between nodes the G431/G474 pair cannot be simulated together.
5. C3 timing: no public instruction timing found, cache misses depend on the flash. Reports must call these times approximate.
6. Radio code stays unverified until a board has run it.
7. Supply: no Basic part, $3 per Extended type; CH32V003F4P6 nearly sold out.

## 12. Not verified

- The direct-boot image: built, never run (emulator not downloadable here), on no chip revision; whether v1.1 silicon still boots it.
- C3 instruction timing; M0+ cycle table; ES0430/ES0431 contents.
- mps2-an505; Renode was not run, only its files were read.
- Terms of the ESP-AT binaries; licences of GD32/AT32 headers; statements marked "from memory".
- All sizes are estimates from the CH32V003.
- Assembly class of parts (Preferred/Extended) can change daily.
