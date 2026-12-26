# An RP2040 measures itself

You need a board with an RP2040, its cable, and nothing else: no program on the computer, no wire, no soldering. It is written for the RP2040-Zero of Waveshare and runs on every board with a crystal of 12 MHz; only the light is at GPIO16 there.

1. **Connect nothing to the pins.** Hold BOOT while you plug the board in. A drive called `RPI-RP2` appears.
2. Copy `rp2040.uf2` onto it. The drive vanishes, and on the RP2040-Zero the light turns a dim blue: the chip measures.
3. After a second or two the light is a dim white, and a drive called `RP2040-TRUE` appears with one file, `RESULT.TXT`. Copy it to the computer; that is all.
   A blinking light says that something never came; the file is there all the same, and just as welcome.
4. Twenty seconds after the file has been read `RPI-RP2` is back by itself, ready for the next program (`BACK_AFTER_MS` in `nihilo.toml`; 0: never).
   Or unplug the board. The program was only in its RAM, and what the board did before it does again.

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

Behind these stands what `exact.c` asks, to a cycle: the core writes the word that starts a unit and sleeps until the unit interrupts it.

| Lines | What |
|---|---|
| `dog_*` | the registers of the watchdog, raw: before it is on, on, 1 ms later, loaded again, with nothing that pauses it |
| `dog_wakes_*` | what might get its time going: loaded with less and with more than it shows, twice, while it is on, and with its tick started anew. It is stopped again long before it could bite |
| `dma_asleep_*` | blocks by size, by bank and by bus |
| `pio_first_by_*`, `pio_33rd_by_*` | the first instruction of a program and the 33rd, by the divider of the clock |
| `pwm_first_wrap_*`, `conversions_exact_*`, `i2c_exact_*` | the first period; 1 to 4 conversions; an address that nobody answers, by the counts of high, low and spikes |
| `uart_exact_*`, `spi_4th_*`, `spi_timeout_*` | a word that a unit hears of itself, and the timeout behind it, with its mask open; `*_status_unmasked` is the raw status with the mask shut |
| `rom_*`, `pll_locks_*` | functions of the ROM; the lock of a PLL |
| `xip_word_*` | one word of the flash by divider and by one or two wires; `_wrong` counts words that read differently |
| `xip_missed_*` | a bit for each of the loads in a row, 1 if it was slow: by the window of addresses, and when lines of one set take turns |

What the simulation may differ by, and why, is in `tolerances.txt`. An earlier record, `../records/rp2040-exact-silicon-b2.txt`, says at `run32_str_sram_4`,
`run32_str_apb_watchdog` and `run32_str_ahb_usb` what 32 stores of three words take: the program printed the wrong number then. For one word it is
66, 162 and 66, in `../records/rp2040-silicon-b2.txt`.
