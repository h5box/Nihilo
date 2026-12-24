# STM32, the motor side (`stm32-motor`)

All STM32 are one package, `registry/mcu/stm32`; you share it with `stm32-comms`.

1. **Within the first hour the skeleton**, pushed so that the other can hang its blocks into it: what a
   block of registers gives (read, write, reset, events), the table of blocks by address, clock gates (a
   block without clock does not answer, as in silicon), reset lines, interrupts into `rt/nh_cortex.h`,
   requests to the DMA; one rig for tests without a translator, after the pattern of
   `crates/nihilo-native/tests/ch32v003/rig.c`. A register or bit that is not modelled is refused aloud
   when firmware relies on it.
2. **Models**, STM32G431 first, from RM0440: clocks, power scales, flash with wait states (too few is a
   fault), its programming and erasing; pins, external interrupts, SYSCFG; TIM1/8 centre aligned with
   repetition counter, dead time, complementary outputs, break input, triggers to the converters; TIM2-4
   with encoder mode, PWM and capture; TIM6/7; ADC1/2 with regular and injected groups, triggers,
   sampling time against the resistance of the source; DMA with its request multiplexer; amplifiers,
   comparators, DAC; CORDIC.
3. **Drivers**: the common `hal.h` for pins, time, PWM, converters; `hal_motor.h`, `hal_encoder.h`,
   `hal_timer.h`, `hal_store.h`, `hal_dac.h`.
4. **G474** (more of the same), then **G031** (other clocks, EXTI and ADC).

`joint` needs `hal_motor.h` first of all: three half bridges in step with the converter and a callback
per period. Do that way through all blocks before you make any block complete.

An independent witness: the KRC actuator publishes a firmware as a finished image for the G431, MIT. It uses
TIM2 centre aligned, ADC1/2 with DMA, SPI1/3, FDCAN1, flash and DWT. Models are right when it runs, and
nothing in them may know about it.

Timers beyond 170 MHz and HRTIM of the G474 can wait. There is no referee for these blocks but the
manual: cite its section at each behaviour that surprises.

Facts: `plan/facts/chips.md`, sections 2, 5, 6, 8 and 9.
