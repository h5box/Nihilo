# An RP2040 measures itself

You need a board with an RP2040, its cable, and nothing else: no program on the computer, no wire, no soldering. It is written for the RP2040-Zero of Waveshare and runs on every board with a crystal of 12 MHz; only the light is at GPIO16 there.

1. **Connect nothing to the pins.** Hold BOOT while you plug the board in. A drive called `RPI-RP2` appears.
2. Copy `rp2040.uf2` onto it. The drive vanishes, and on the RP2040-Zero the light turns a dim blue: the chip measures.
3. After a second or two the light is a dim white, and a drive called `RP2040-TRUE` appears with one file, `RESULT.TXT`. Copy it to the computer; that is all.
   A blinking light says that something never came; the file is there all the same, and just as welcome.
4. Unplug the board. The program was only in its RAM, and what the board did before it does again.

What it does not do: it never writes the flash, leaves the regulator alone, runs at 125 MHz and no faster, and drives no pin but the light's.
`RESULT.TXT` has no serial number in it, nor the number of the flash.

## For whoever compares

    nihilo firmware                    # writes build/firmware/rp2040.uf2
    nihilo compare RESULT.TXT          # beside what the simulation says

`memory = "ram"` in `nihilo.toml` is what puts the program there. Everything is measured twice, and `nihilo compare` lays the first beside the first and the
second beside the second. Times are cycles of the core, 8 ns, by its SysTick, unless the name has another unit.

| Lines | What |
|---|---|
| `run32_*` | 32 instructions of a kind in a row; `run32_nothing` is what the stopwatch itself takes |
| `run32_ldr_*`, `run32_str_*`, `run32_str_4_nop_*` | loads and stores by where they lead: RAM, ROM, the port of the core (SIO), units behind each bus; the last with four `nop` between two stores |
| `divider_*`, `quotient_*`, `rest_*` | the divider of SIO: when its result is there, and what it says to a zero |
| `into_interrupt` to `wakes_after` | the way into a handler and out of it, from one to the next, and out of `wfi` |
| `cycles_in_*`, `cycles_asleep_*`, `timer_*` | SysTick against the timer of microseconds |
| `khz_32_*` | clocks by the chip's own counter of frequencies, in 1/32 kHz; `rosc` is the ring oscillator |
| `conversion`, `temperature_*` | the converter at its inner sensor: 0 to 4095, scatter in thousandths |
| `uart_*`, `spi_*` | words that a unit sends to itself, without a pin: until the word is heard, and until the unit rests |
| `i2c_*` | an address that nobody answers. The unit's inputs are held high inside the chip and its outputs off, so it never sees its own clock; whether it gets to an end like this no document says |
| `pwm_*`, `pio_*`, `dma_*` | periods, small programs, transfers of a block |
| `watchdog_counts_in_1000_us` | 2000, if it counts twice for each microsecond (RP2040-E1) |
| `xip_*` | words of the flash, read through the cache and past it |

The simulation gives one time to all loads and stores that are not in the flash, and reads the flash through the cache at every address: there it is known to be
off, and the chip's answers are what will set it right.
