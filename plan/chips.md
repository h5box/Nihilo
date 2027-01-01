# The chips: where it stands on 1 January 2027

On `claude/nihilo-cortex`, for the preview of 4 January ([preview.md](preview.md)):

- One number, `nihilo = 1`, for the language, `hal.h` and `nh_model.h`; `nihilo init` writes it.
- The hub and the loader of `firmware/bus-loader` tell each other which protocol they speak. HELLO, ENTER and STATUS stay as they are for ever, or no later hub could ask an old loader anything.
- `firmware/live` takes up to 12 numbers by their names, each with a unit and limits. `rp2040-live`, `rp2040-servo` and the two STM32 of `examples/truth` go along.
- Where `hal_store.h` keeps a block is promised, and a test holds every chip to it. It found that an ESP32-C3 with many constants was linked across its settings.
- `hal_text.h`, `hal_uart_stop()`, and an `spi` whose `miso` or `mosi` leads nowhere takes no pin for it.

**Not tried:** any of it on a real chip. Nobody connects one before its owner has agreed.

**Next**
1. A real board, once the owner has agreed: `examples/truth/rp2040-live`, then `stm32g431-live`. Both run in the RAM only.
2. Real programs for the STM32F103 and the STM32G431, tried in the simulation first.
3. `plan/findings.md`, "chips": three are left. Two of them, PMP and MPU, change what translated code does at each load and store.

**Known, and not begun**
- The flash of an STM32F103 cannot be written in the simulation: PM0075 has not been read. It is refused with its name (docs/LIMITS.md).
- Changes to `nihilo-ir` or `rt/` make every kept answer of a simulation void: collect them, and hand them over at once.
