# ESP32-C3 (`esp32`)

The whole chip is yours: `registry/mcu/esp32c3`, parts, start-up, models, drivers, programming. The
translator speaks rv32imc already, so nothing holds you up. It comes as the module ESP32-C3-MINI-1-N4
(C2838502) first, antenna over the edge of the board.

1. **By 17:00 UTC the first program**: direct boot, PLL, watchdogs stopped, a pin, a serial port, time. Judge is
   Espressif's own emulator: `esp-develop-9.2.2-20260417`, sha256
   `547f03e04701a92cbb699f7f7d015adc1f5b5ef93cbb94c0dd9b7107e2d84e77`, with `-icount 3`. If GitHub refuses
   espressif/qemu to your session, ask with `add_repo` for reading; if that is refused, let the test
   recipe of this repository fetch it.
2. **Then what machine A needs**, in this order: UART at 1 Mbit/s on one wire (`hal_half.h`), USB serial
   (`hal_usb.h`), pins with interrupts, ADC, I2C, PWM. `arm` waits for the first two.
3. **Then the rest**: SPI with DMA, storage in flash (`hal_store.h`), TWAI (`hal_can.h`, classic frames only), RMT for
   lamps, periodic callbacks, sleep. All of it passes the suite of `stm32-comms`.
4. **Module and board**: pins with what they do at reset (strapping pins, the ones that are high at start),
   keep-out of the antenna, 15 mm free in a housing, decoupling after the maker's guide; the image for the
   factory and the command that writes it.
5. **Network**, only when all this is done: an interface of our own for packets with a simulated medium. What
   no board has proven is called unproven wherever it appears.

No ROM function is called: they moved between revisions of the silicon. There is no published table of
instruction times: the report calls times approximate.

Facts: `plan/facts/chips.md`, sections 3, 4, 6 and 7.
