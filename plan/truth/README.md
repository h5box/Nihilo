# A real chip answers

On 24 December 2026 firmware of this repository ran on a real chip for the first time: a real ESP32-C3 board on
USB, revision v0.4 of the chip, 4 MiB of flash inside, nothing at its pins, a computer with Windows. It is there
until 25 December, 14:00 UTC. The integrator is the only one who can reach it: whoever wants something asked writes
a program and a list of steps, and gets the record back within minutes.

## What was run

- `registry/mcu/esp32c3/test-usb` as it stood in 4098e21f, flashed as compiled. The direct start works. Its beat of
  10 kHz (`96 beats in 9950 us, all watched`), echo, 4096 bytes in a row, a port that nobody reads (`not fetched`),
  the refused 3 MHz and the reason of the reset are word for word those of the simulation.
- `make_truth.py` here: it writes a program that measures its own chip and says `name value`. The same image ran in the
  simulation and on the chip. `records/` holds what both said, `compare.py` puts them side by side.

## What the chip has told

| what | simulation | chip | |
|---|---|---|---|
| one line of 32 bytes from flash that the cache does not hold | 1154 cycles | 1171 | right within 2 %; the ROM leaves SPI0 at 20 MHz with one data line, `SPI_MEM_CLOCK_REG` = 0x30103 |
| the same for **data** in flash | nothing | 1171 | code and constants share the cache, and constants cost the same |
| `div`, `divu`, `rem`, `remu` | 1 | 32, or 33 | |
| `mulh` | 1 | 5 | `mul` is 1 in both |
| load from RAM or from the cache | 2 | 1 | and one more if the next instruction needs it: that was right |
| store | 2 | 1 | |
| `j`, `jal`, `jr` | 3 | 2 | taken branches cost 3 in both |
| `csrr mstatus` | 1 | 4 | |
| load from a unit (GPIO, SYSTIMER) | 2 | 4 | store 5; the RTC 24 |
| code in RAM that loads or stores | as above | 0.28 more each | both want the same memory |
| from an edge at a pin to the first line of its handler | 165 | 157 | |
| from a request of the computer to `main` | 15 ms | below 10 ms | the reset is a pulse at the edge of RTS: the chip runs while RTS still stands |
| 40 bytes through UART1 on one pin, 9600 Bd to 5 MBd | all right | all right | times within 3 %, 10 % at 5 MBd |
| 128 bytes through SPI2 with MOSI and MISO on one pin, 1 to 40 MHz | 0 right | all right | the model does not lead a pin back to its own unit |
| PWM 50 Hz, 1, 20 and 100 kHz | | | periods and widths right to what a loop can see |
| watchdog of 1000 ms | | 1.13 s | inside of the promised 1 to 1.25; the port vanishes from the computer for half a second |
| `hal_sleep_ms(100)` | 100.003 ms | 100.010 ms | |
| 4096 bytes to the computer | 8.4 ms | 32.5 ms | that computer fetches two packets a millisecond |

## A fault that no simulation had shown

`hal_store_write()` failed on the chip whenever one of the pieces of 64 bytes that it writes began with an even byte:
after an erase or a program operation the controller SPI1 itself waits for the flash. `SPI1_USR` is gone by then, `SPI1_FLASH_PE` still
stands, and a command that comes meanwhile is forgotten. The driver looked at the first bit only, took the bytes that it
had just written for the status of the flash, and went on. Waiting for `SPI1_CMD` to be 0 repairs it: 8 of 8 failed
before, 8 of 8 right after. The model has to keep the second bit as long as the chip does.

## Starting and flashing

- The pins that say how to start are read at power-on and at a reset by the RTC watchdog, not at the reset that a
  computer asks for. A board that was plugged in with BOOT held, or whose flash was blank, stays with the loader after
  `esptool` until `--after watchdog-reset` (esptool 5).
- The driver of Windows passes RTS on only when DTR is set as well: `lines.py`. Without a time limit for writing, the
  first write to a quiet port fails.

## Not asked yet

Lamps at IO8 or IO10, trains of pulses, I2C, CAN, the converter against a known voltage, the radio, currents, heat.
