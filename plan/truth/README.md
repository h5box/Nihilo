# A real chip answers

On 24 December 2026 firmware of this repository ran on a real chip for the first time: a real ESP32-C3 board on
USB, revision v0.4 of the chip, 4 MiB of flash inside, nothing at its pins, a computer with Windows. It is there
until 25 December, 14:00 UTC. The integrator is the only one who can reach it: whoever wants something asked writes
a program and a list of steps, and gets the record back within minutes.

## What was run

- `registry/mcu/esp32c3/test-usb` as it stood in 4098e21f, flashed as compiled. The direct start works. Its beat of
  10 kHz (`96 beats in 9950 us, all watched`), echo, 4096 bytes in a row, a port that nobody reads (`not fetched`),
  the refused 3 MHz and the reason of the reset are word for word those of the simulation.
- A program of 200 KB with constants and code beyond the first pages of 64 KiB, and marks at 512 KiB, 2 MiB and 4 MiB:
  all of the flash stands in both windows after a direct start, page by page in its order.
- `make_truth.py` here: it writes a program that measures its own chip and says `name value`. The same image ran in the
  simulation and on the chip. `examples/truth/records/` holds what both said, `compare.py` puts them side by side.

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

## A fault that no simulation had shown, and a repair that was none

`hal_store_write()` loses what it should keep. While the flash is busy with an erase or a program operation, the
controller SPI1 drops every command: `SPI1_USR` is clear again after 46 to 55 cycles in place of 127, nothing has gone to
the flash, and **the buffer stands as it was**. The driver takes its first bit for the status of the flash. Where it is 1
by chance the driver asks again until the flash answers, and all goes well. Where it is 0 the driver goes on: the program
operation is dropped, and so may be the reading back, which then compares the buffer with itself.

What stood here before, that `SPI1_FLASH_PE` stands until the flash is ready, is wrong. `store/` has measured it: that bit goes
together with `SPI1_USR` when the last bit is out, 211 cycles after the start of an erase and 2251 after that of 64 bytes.
Waiting for it has repaired nothing, and that 8 of 8 blocks were right afterwards was luck. The run of hours has shown it: six blocks
kept, then eleven refused in a row, for the old block stays, and with it its bit.

| 80 blocks of 8, 200 and 2040 bytes, `store-many/` | kept | refused | said to be kept, but lost |
|---|---|---|---|
| driver of 2bfabb04 | 0 | 51 | **29** |
| the same with the buffer set to "busy" before every question, `../patches/store-busy.patch` | 80 | 0 | 0 |

An erase of a blank sector took 33.5 ms, of a used one 34.6 and 36.0; 64 bytes took 168 us. All questions are dropped until the
flash is ready: no answer ever said "busy". `examples/truth/records/store-revision-0.4.txt` holds every number.

## The flash can be read seven to twelve times faster

`speed/` tries every way to read it, `examples/truth/records/flash-reading-revision-0.4.txt` is what came out. Cycles of a core of
80 MHz for a line of 32 bytes that the cache lacks, some 10 of them the loop that measures:

| | 20 MHz | 26.7 | 40 | 80 MHz | |
|---|---|---|---|---|---|
| 0x03, one line | **1175** | 882 | 593 | 253 of 2048 words wrong | what the ROM leaves |
| 0x0B, one line | 1207 | 906 | 609 | 312 | |
| 0x3B, two lines for the data | 697 | 523 | 354 | 184 | |
| 0xBB, two lines for all | 633 | 475 | 322 | **168** | |
| 0x6B, four lines for the data | 442 | 332 | 226 | 120 | |
| 0xEB, four lines for all | 362 | 272 | 186 | **100** | |

200 times 8 KiB in each of the last three ways at 80 MHz: not one word wrong. The law: clocks of the flash (8 for the
command, 24 bits of address and 256 of data by the number of lines, the dummies) times the divider, and 16 more, 18 at
half and a third of the clock, 23 at a quarter.

What to write, from code in RAM, without interrupts, SPI0 at 0x60003000; names from Espressif's `soc/spi_mem_reg.h`:

- 0xBB: `CTRL` (0x08) |= bits 3, 13, 18, 19, 23 (the lines stay high between address and data, or the flash could take
  what it sees there for its continuous mode); `USER` (0x18) |= bit 29; `USER1` (0x1C) = 23 << 26 | 3; `USER2` (0x20)
  = 7 << 28 | 0xBB; `CLOCK` (0x14) = 0x80000000; then empty the cache: `EXTMEM_ICACHE_SYNC_CTRL` (0x600C4028) = 1 with
  address and size 0, and wait for its bit 1.
- 0xEB: bit 24 in place of 23, `USER1` 23 << 26 | 5, command 0xEB, and before it `IO_MUX` of the pins 12 and 13 as that
  of pin 14: the ROM leaves them as plain pins. It works only if bit 1 of the second status register of the flash (command
  0x35) is set. Here it is; whether it is on another board has to be asked, not assumed.
- No further cycle is needed at 80 MHz, as in Espressif's own loader. The middle of the window: with one dummy more, the
  input later by half a cycle, by one, and by all four steps of `DIN_MODE` 3 is right, by one and a half is on the edge.

## Starting and flashing

- The pins that say how to start are read at power-on and at a reset by the RTC watchdog, not at the reset that a
  computer asks for. A board that was plugged in with BOOT held, or whose flash was blank, stays with the loader after
  `esptool` until `--after watchdog-reset` (esptool 5).
- The driver of Windows passes RTS on only when DTR is set as well: `lines.py`. Without a time limit for writing, the
  first write to a quiet port fails.

## Second round: the repaired drivers, and more questions

Run at 15:05 UTC with the drivers of 4b36c31f; `more/` is the program, `examples/truth/records/more-*` what came out.

- Settings: `hal_store_write()` gave 0 and all 200 bytes came back, in 40 ms. That was luck, see above.
- **The flash is read with 80 MHz over two lines from the first line of `main()` on:** 168 to 172 cycles for a line instead of 1171.
  Forced to find its pattern wrong, the start-up code leaves everything as the ROM had it, and the program runs as slowly as before.
- **The cache throws out what came first, not what was used least:** with nine lines for eight places the first one is gone,
  also when it was read again just before (`gone_of_9_first_used_again 9 0 0 0 0 0 0 0 0`).
- **The core goes on as soon as the word is there** that it waits for, 64 cycles after it asked; the rest of the line comes behind it.
- **A division takes 3 cycles and one more for every zero in front of the divisor**: 3 for 0xffffffff, 28 for 77, 32 for 7, 34 for 1,
  35 for 0; signed ones by the amount of the divisor. The dividend does not matter, and neither does what is asked for.
- **Data that is not aligned is no error:** two accesses if it crosses a word, one if not. The simulation refuses it.
- **I2C with nobody there** gives the same answers as in the simulation, and takes 1 % less.

How even a beat of 20 kHz is, in cycles between two calls of `hal_every()`; 4000 would be perfect:

| main() meanwhile | simulation | chip | with the flash as slow as the ROM leaves it |
|---|---|---|---|
| does nothing | 3996 to 4003 | 3998 to 4001 | 3998 to 4002 |
| divides | 3992 to 4006 | 3946 to 4042 | 3946 to 4042 |
| reads constants that the cache does not hold | 3988 to 4004 | 3767 to 4120 | **2358 to 5895** |
| switches interrupts off and on | 3996 to 4006 | 3992 to 4007 | 3992 to 4005 |
| asks for the time | 3978 to 4010 | 3943 to 4056 | 3962 to 4005 |

**A second fault, this time in both worlds:** with SCL held low a transfer gives `HAL_ETIMEOUT` after 1.17 s and not after the
5 ms that the driver means. It counts them with `hal_cycles()`, which stand still in `hal_idle()`.

## Third round: a CAN controller alone, and the signal for lamps

`third/`, 15:13 UTC, `examples/truth/records/third-revision-0.4.txt`.

- **CAN with nobody else on the bus** (TX and RX on one pin): the counter for errors while sending grows by 8 with every attempt, stays at 128,
  the controller is "error passive", goes on trying for ever and never leaves the bus, as ISO 11898 wants it. In the simulation the
  controller does not hear its own pin, takes that for wrong bits and leaves the bus: the model leads no pin back to its own unit yet.
- **`hal_pulses()`**, looked at with SPI2 on the same pin 40 million times a second: 300 and 900 ns of 1250, 400 and 800 of 1250, 250 and
  600 of 900 are what was asked for, each of them, to one look of 25 ns. 480 pulses take 1 % longer than in the simulation.

`soak/` works for hours: a megabyte of flash read every ten seconds, settings written every five minutes, a beat of 1 kHz counted
against the clock, a kilobyte echoed after each line. After 81 minutes: 483 echoes without a wrong byte, 4.87 million beats, every sum
of the flash right, and 11 of 17 stores refused, see above. It runs again with the repaired driver.

## The black box

`box/`: a program with the black box of `registry/firmware/black-box`. `steps.json` moves a pin twice, stops the program until its
watchdog bites, and asks for the box. What the port says from `@box` to `@end` goes into a file, and in `plan/truth/box`
`nihilo replay FILE` plays it to the simulated chip.

`examples/truth/records/box-revision-0.4.txt` is what a chip of revision 0.4 answered to the first version of that program (without `look`
and `keep`, and with `starts` as a state). The box outlived a reset over USB and one by the watchdog, with all three starts
in it. Played to the simulated chip it differs in one thing: `work`, 20000 rounds of multiply and add, took 1752 us each
time and 1502 us in the simulation. The loop jumps to an instruction of 4 bytes that does not lie at a multiple of 4, for
which the chip needs one cycle more each round.

`examples/truth/records/box-2-revision-0.4.txt` is from the program as it is now, twice the same but for 1 us at the end, with five starts in one
box. `nihilo replay` finds all presses, states and starts at the same moments, and three durations that are other ones:

| | chip | simulation | |
|---|---|---|---|
| `work`: 20000 rounds of multiply and add | 1752 us | 1502 us | the jump of above |
| `look`: 1000 calls of `box_note()` with a value that stays | 1690 us | 1541 us | the chip is 9.7 % slower |
| `keep`: 1000 calls with one that changes each time | 3121 us | 3413 us | the chip is 8.6 % faster |

So a look at a value costs 1.7 us on this chip and a change that is kept 3.1 us. No piece of the design with other parts, joints or
bridges does that, and `nihilo replay` says so: it is the model of the processor.

## Fifth round: when a UART begins to listen

`fifth/`, `examples/truth/records/fifth-revision-0.4.txt`. UART0 listens to a pin that UART1 drives; its input is switched from a constant 1 to the pin
at a chosen time after the falling edge of the start bit.

- **A receiver that comes late still gets the character right, as long as it comes in the first half of the start bit.** At 115200 Bd: 40 of 40
  up to 322 cycles behind the edge, none from 357 on (half a bit is 347). At 1 MBd: 40 of 40 up to 17 cycles, some up to 27, none from 32 on
  (half a bit is 40; about 18 cycles go by before the unit has seen the edge).
- Coming later it takes the next falling edge for a start bit: 0x01 becomes 0xC0, 0x00 becomes 0x80, and 0xFF is lost. No error of the frame.
- The simulation loses the character as soon as the receiver comes after the edge at all. That is on the strict side.
- `hal_half_write()` of 8 bytes at 1 MBd takes 6534 or 6535 cycles in 1000 of 1000 runs (simulation 6487), also while the computer floods the
  chip's USB unit; 6400 of them are the bits. The pin is given back 6 or 7 cycles after the end was seen.
- An answer that begins with the very end of the stop bit is received whole (the simulation wants 16 cycles more); one that begins 8 cycles
  before it is not.

## What instructions cost

`cost/` and `cost-more/`, `examples/truth/records/cost-*`; each sequence a thousand times, in flash that the cache holds. Cycles on the chip, and in the
simulation of 955b8c72 where that differs:

| | chip | simulation |
|---|---|---|
| load or store, RAM, any width | 1 | 2 |
| the next instruction needs what was loaded | 1 more | the same |
| load of a constant from flash, by code in flash | 2 (both want the cache) | 2 |
| the same, by code in RAM | 1 | 2 |
| `j`, `jal`, `c.j` | 2 | 3 |
| `jr`, also as a return | 2, or 3 if the instruction before wrote its register | 3 |
| branch taken | 3 | 3 |
| branch or jump to the word behind the next (8 bytes on) | 1 more | the same as others |
| branch or jump to an instruction of 4 bytes that crosses a word | 1 more | 0 |
| `csrr`/`csrrci mstatus`, `fence` | 4 | 1 |
| the count of cycles (0x7e2), `mscratch` | 1 | 1 |
| load from GPIO, UART, SYSTIMER | 4 | 2 |
| store to GPIO, SYSTIMER | 5, nothing goes on meanwhile | 2 |
| load from SYSTEM or the map of interrupts | 2 | 2 |
| load from the RTC's registers | 24 | 2 |
| `mulh` | 5 | 1 |
| `divu`, `remu` | 3 and the zeros in front of the divisor | 1 |
| code in RAM: `lw` or `sw` among instructions of 4 bytes | up to 1 more | 0 |
| `hal_micros()` | 51 | 27 |

Two things stay open: a call to the word behind the next whose return goes to the word before (8.75 cycles for call, return and jump where the
table says 8), and exactly when code in RAM waits for data in RAM.

## Not asked yet

Lamps at IO8 or IO10, I2C and CAN with a partner, the converter against a known voltage, the radio, sleep, heat.

## A black box that has been in the flash

`box-flash/`, `examples/truth/records/box-flash-revision-0.4.txt`: the box of `diag/black-box` with two starts in it is written into the flash, the program
hangs on purpose, the watchdog bites, and the box is read from the flash and printed: whole, its sum is right. Writing it takes
44 ms on the chip (43 the time before) and 77 in the simulation: the erase is modelled too slow, for a sector that is in use.
The RAM of the box outlives the reset by the control lines, which the ROM calls 0x15, and that by the watchdog. A computer notices
only 2.1 s after the bite that the port was gone, and says nothing until then: what is sent meanwhile is lost.

## What a computer does with the port

`asleep/`, `examples/truth/records/asleep-port-revision-0.4.txt`. Windows 11, after the chip has started anew:

- It resets the bus **twice**: the frames begin 72 ms after the first reset, stop 61 ms later with the second, and are back 72 ms after that.
  The simulated computer resets once and sends frames after 50 ms.
- It asks for data (IN) only while a program has the port open. The simulated one asks 13 ms after the frames, whether anybody listens or not.
- A program that closes the port and opens it again three seconds later is not seen by the chip in any way: frames go on.
- After a reset by the control lines there is no reset of the bus at all: the unit of the port goes on without the core.

## What it draws

`stairs/`, 24 December, with a meter for USB (POWER-Z KM003C, a mean each half second) between the cable and the board; `examples/truth/records/current-revision-0.4.csv` holds all
means of 140 s, `stairs/steps.py` makes the table of them. The board has a linear regulator, a red light that is always on and a blue one at IO8. Three rounds, 5.038 V;
the rounds lie within 0.05 mA of each other.

| `main()` for three seconds | whole board | the chip alone, about | simulation |
|---|---|---|---|
| waits (`hal_idle()`), USB runs | 18.11 mA | 17.3 | 18 |
| nothing at full speed, code in the cache | 21.42 | 20.6 | 22 |
| multiplies | 21.08 | 20.3 | 22 |
| loads and stores in RAM | 23.99 | 23.2 | 22 |
| reads the flash, always a line that the cache lacks | 29.18 | **28.4** | 22 |
| waits, blue light on | 18.64 | | |
| toggles eight pins with nothing at them | 23.48 | 22.7 | 22 |
| UART0 sends at 1 MBd | 21.22 | 20.4 | 22 |
| text to a computer where nobody reads | 18.09 | | |
| writes 200 bytes into the flash each half second | 18.29 | | |

The chip alone is the board less 0.8 mA: with the button RST held the whole board takes 0.98 mA (0.95 to 1.04, `examples/truth/records/current-held-in-reset-revision-0.4.csv`),
and some 0.2 to 0.3 mA of that may flow only then, through the pull-up of EN. So the simulation is 4 % too high at rest, 7 to 9 % in plain work, 5 % too low with RAM and
**22 % too low where a program lives from flash that the cache does not hold**. Not measured: the radio, any sleep, pins with something at them, another temperature than that of a room.

## A program with a short watchdog keeps new programs out

A program that calls `hal_watchdog_start(500)` gets into the chip once and is never replaced over USB: `esptool` says "write timeout" or "no serial data received" each time.
`loader/watch.py` shows why. The driver takes the watchdog of the RTC. The computer's way into the loader over USB is a reset with cause 0x15, which does not clear that unit; so it goes on counting
while the loader waits for commands, and 0.56 to 0.57 s after the reset it bites and starts the old program. `esptool` switches it off only after that. With 5000 ms, as in `soak/`,
nobody notices. `loader/calm.py` gets through: it sends the three writes that stop the watchdogs within 0.22 s of the reset, and the port stays; `esptool --before no-reset` then does the rest.

The simulation cannot show it: its reset clears the setting for every cause, and its computer has no way into the loader. (The button BOOT held while the cable is plugged in works always, on a board that has one.)

## The firmware of the arm board on a bare chip

`arm-bare/`: the image of examples/arm-driver, 16308 bytes, on the bought board with nothing connected, and the same bytes in the simulation.

- Every answer to 27 questions is the same, byte for byte, twice on the chip and in the simulation. One question a thousand times: a thousand right answers in both.
- An answer took 20.4 ms in the middle on the chip and **0.6 ms** in the simulation, as long as 1 Mohm to 3.3 V stood for "nothing" at the two lines of I2C. With the same 1 Mohm to ground
  it takes 20.0 ms there as well. So the open lines rest low on the board, each try to talk to the monitor waits its 5 ms for a clock that does not rise, and the loop goes round in 20 ms.
  An open pin has to be asked both ways; which of the two it is no simulation can know.
- At LeRobot's pace, 50 rounds a second, the board's own question was answered 0 of 50 times on the chip, 44 of 50 in the simulation with the lines low and 50 of 50 with them high: an answer after 20 ms falls just behind
  or just before the end of the round. A board with a working monitor answers at once; one whose I2C is stuck is mute to LeRobot's questions about itself while its servos are still led.

## Switched off by its computer

`examples/truth/records/asleep-disabled-revision-0.4.txt`: Windows switches the USB device of the board off and on again, three times, with `examples/truth/asleep` on the chip. Off
means: no more frames, at once, and nothing else; on again is two resets, 105 ms apart, with frames in between and after them. Frames go on without any program at
the port; the first question for data (`asked`) comes only when somebody opens it.

**`hal_usb_given_up()` is wrong in one case out of three.** Off for 8.4 s and for 3 s, after a program had opened the port: nothing is said, as it should be. Off
for 6 s when nobody had opened the port since the device was found: after one second the driver says that the computer has given up. A firmware that then pulls its
plug (`hal_usb_replug()`) would do so whenever a computer goes to sleep whose user has not opened the port, and might wake it up again and again. The driver takes
the first question for data as the sign that the device was found; it needs another one, such as frames that go on for more than some seconds after a reset.
Whether a computer that sleeps looks the same as one that switches the device off, nobody has tried.

## How a computer finds a device, and when it gives one up

`examples/truth/records/found-revision-0.4.txt`: what the words of the endpoints show while Windows finds the port again after the chip has pulled its plug. A reset of 71 ms; 59 ms
later the first question; right after the answer a second reset of 71 ms; 59 ms later the address, and 0.48 s after the first reset it is done. The mark of a reset
comes at its beginning, and from there until the first question the word at 0x38 (`out0`) reads 0. **After the first question it never reads 0 again until the next reset**: that is
the sign for "found since the last reset", without any program at the port.

`examples/truth/records/found-mute-revision-0.4.txt`: a device that never answers. Windows resets it four times, 0.10, 0.73, 1.43 and 2.14 s after the plug, each time for 71 ms, and 2.34 s after
the plug the bus moves for the last time: nothing more for the 37.7 s that the chip kept quiet. Then the chip pulled its plug again and answered, and was found at once. A computer that
gives up looks the same on the wires as one that sleeps or switches the device off; only what was asked before tells them apart.

The first reset came 2.0 s after the plug in the first of the two runs and 0.1 s after it in the second. Why, nobody has found out; a driver that waits for it must wait longer than 2 s.

## Crashes, and the watchdog that no longer keeps programs out

`examples/truth/records/crash-revision-0.4.txt`, 25 December 2026. The driver of 37269646 lets a computer load a new program: ten times out of ten over a firmware with a watchdog of
500 ms, where the driver before had failed seven times out of seven. A program that hangs is freed after the time that was asked for, and the port stays; if the clock
of that watchdog is off, the one of the RTC frees it after eight seconds.

The chip is more patient than our simulator: a store to address 0 and a load from nowhere raise nothing on it, they are lost, or read 0. The simulator stops there and
says where, which a program should be glad of, but a real device goes on.
