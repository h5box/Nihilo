# STM32, communication (`stm32-comms`)

All STM32 are one package, `registry/mcu/stm32`; you share it with `stm32-motor`, who pushes the skeleton
in the first hour. Until then: the parts and the suite.

1. **`package.nhl`** with STM32G431CBT6 (C529355), STM32G474RBT3 (C1235414), STM32G031G8U6 (C432211): pins,
   alternate functions, supplies, decoupling, boot pin, reset, SWD, current by clock. ST publishes the pin data
   of all its chips under BSD-3 (`STM32_open_pin_data`): a generator below `tools/` that keeps the notice is
   better than typing. The compiler chooses pins; with alternate functions each signal has its own
   choice, contract C2, `lang/pins.rs` is yours.
2. **One suite of driver tests for every chip**: one firmware per function of `hal.h` and of each `hal_*.h`,
   one device per chip, the same scenarios. It runs on the CH32V003 today; what a chip does not have
   is skipped by its `HAL_HAS_..`, and the summary says so.
3. **Models** from RM0440 and RM0444: USART and LPUART with FIFO, driver enable and half duplex; I2C with its
   timing register; SPI with 4 to 16 bits; FDCAN with message RAM, filters, queues, error counters, bit rate
   switch and its delay compensation; watchdogs; USB full speed device. Buses are messages, contract C3.
4. **Drivers**: serial port, I2C and SPI in hardware, `hal_spi.h`, `hal_can.h`, `hal_half.h`, `hal_usb.h` (a
   serial port over USB), watchdogs, reset reasons.
5. **Programming**: what the factory test writes through SWD, the program in the package and its
   command, the option bytes.

First: serial port and SPI (the encoder of the joint hangs on it), then FDCAN, then the rest.

Renode has models for the USART, I2C, DMA, ADC and timers that G0 and G4 share: the same firmware can run
there as a second opinion. Its CAN is not the one of these chips.

Facts: `plan/facts/chips.md`, sections 2, 5, 6, 8 and 9.
