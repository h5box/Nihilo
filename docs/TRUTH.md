# What a real chip said

On 24 December 2026 firmware of this repository ran on a real chip: a real ESP32-C3 board on USB, revision v0.4 of the
chip, 4 MiB of flash inside, a computer with Windows. Nothing was connected but the USB cable. The programs measure their
own chip and say `name value`; the same image runs in the simulation. They stand in [examples/truth](../examples/truth/README.md),
with what the chip answered in `records/` and a way to ask your own: one chip of one revision is little to go by.

On 26 December an RP2040 (two Cortex-M0+, silicon B2) measured itself, twice, with a program that lay in its RAM only: `records/rp2040-silicon-b2.txt`. 51 of 67 short sequences of instructions took
exactly the cycles of the simulation. The other 16 used what stands around the processor: a load or store at the ports (SIO) takes one cycle and not two, one at the slow bus (APB) four or five and not two, a
load from the memory of USB three. The model has taken that over, with the ways of DMA, SPI and the cache of the flash that hang on it, and the chip was asked again, with a longer list (`records/rp2040-exact-2-silicon-b2.txt`).
All 67 are right to the cycle now, and of seven new ones six; three words that one LDM fetches from SIO take five cycles there and two in the model. Of all 852 values 680 are those of the simulation to 1 %. Most of the rest
are a few cycles in which a unit hands a word from its own clock to that of the bus; DMA of 256 words beside a core at work takes 313 cycles and 270 in the model, where the two never wait for each other. What may differ, and
why, stands beside each program in its `tolerances.txt`, and `cargo test -p nihilo --test compare` holds the model against the records. It is one chip, and a model corrected by it, which says little about the next one: the
RP2354A has other cores and other buses, and nobody has asked one.

Its drivers then tried themselves, twice, from the RAM again (`records/rp2040-drivers-silicon-b2.txt`): delays, sleep, a beat of up to 33 kHz, PWM and the pulses of a lamp, watched at the pin by a machine of the
chip itself; UART at six settings up to 7.8 MBd, half duplex up to 3 MBd, SPI in all four modes at 1 MHz and in two of them up to 62.5 MHz, each heard by the chip itself; and the serial port over USB. No byte was wrong, none was lost but the 44
for which the driver has no room. 141 of 153 values are those of the simulation to 1 %, among them, since the model knows the buses, SPI at 62.5 MHz (256 bytes in 90 us). Off are seven cycles in front of the first word
of SPI; 16 readings of the converter, 157 us and 80 in the model, at a pin that nothing held: `hal_adc_read()` divides, which this core does in steps, and the simulated pin read 0, which is quick to divide; and USB, which carried
259 kB/s on that computer and 130 kB/s in the simulation. Not tried: the flash, the second core, and anything at a pin.

A fourth program asked its open pins, its I2C with nobody there and its converter (`records/rp2040-pins-silicon-b2.txt`, twice). What a pin does is seen by the core in the third cycle, in the first with the two flip-flops
bypassed, and an edge wakes it in ten; the model does the same now. The rest is left as it was, on the side that a design has to stand: the resistors of the chip pull an open pin up in 28 to 41 cycles and down in 35 to 54, those of
the model in 53 and 78; an open pin of the chip kept its level for the 10 ms that it was watched, and in the model the greatest leakage of the datasheet pulls it low; and the converter draws some current from its pin, which the
model leaves out: 172 steps of 4096 below the supply through the pin's own resistor.

Its watchdog bites, and our driver of it works (`records/rp2040-dog-silicon-b2.txt`, twice the same to the letter): set to 200 ms and left alone, it reset the chip after 199 999 us; fed, it let the chip go on for the second
that was asked for; and a reset by hand came at once. The register REASON told the two apart, and the ROM began the program in the RAM anew each time, as its scratch registers asked. Only the TIME that the register CTRL shows
stands still, at 1000000, whatever is loaded and while it counts (`dog_*` in `records/rp2040-exact-2-silicon-b2.txt`): nobody should wait for that number to change, and the driver does not read it.

What it draws in fifteen steps of work and rest is in `records/rp2040-current-silicon-b2.txt`, measured in the USB cable, so with the regulator and the lamp of the board: 23.1 mA asleep at 125 MHz, 27.8 mA while the
DMA copies, 3.0 mA asleep at 12 MHz. The package takes from there what the chip draws at rest and at work; what DMA, PIO and the other units take on top of that is left out.

Nothing else has run on a real chip: no CH32V003, no STM32, no RP2354A, no board that this compiler has made.

## What it showed

**A driver lost data.** `hal_store_write()` said that a block was kept, and it was not. While the flash erases or programs, the
controller drops every command and leaves its buffer as it was, so the driver took its own old data for the answer of the flash.
No simulation had shown it. The model does the same now, the old driver fails in it, and the new one writes "busy" into the
buffer before every question.

| 80 blocks of 8, 200 and 2040 bytes, `store-many` | kept | refused | said to be kept, but lost |
|---|---|---|---|
| the driver as it was | 0 | 51 | **29** |
| the driver as it is | 80 | 0 | 0 |

A first repair had been wrong: 8 of 8 blocks were right with it, by luck, and it took a run of hours to see that. Hence the
rule: a repair counts when the old program fails in the same test.

**The flash was read seven times slower than it can be.** The ROM leaves it at 20 MHz with one data line, 1171 cycles of 80 MHz
for 32 bytes. The start-up code now takes 80 MHz and two lines, reads a pattern to see that it is right, and goes back if not.
200 times 8 KiB were read like that without a wrong word. Forced to find its pattern wrong, it left everything as the ROM had it.

| cycles for a line of 32 bytes | 20 MHz | 26.7 | 40 | 80 MHz | |
|---|---|---|---|---|---|
| 0x03, one line | **1175** | 882 | 593 | 253 of 2048 words wrong | what the ROM leaves |
| 0x0B, one line | 1207 | 906 | 609 | 312 | |
| 0x3B, two lines for the data | 697 | 523 | 354 | 184 | |
| 0xBB, two lines for all | 633 | 475 | 322 | **168** | what the start-up code sets |
| 0x6B, four lines for the data | 442 | 332 | 226 | 120 | not every flash is ready for it |
| 0xEB, four lines for all | 362 | 272 | 186 | 100 | the same |

**A clock held low stopped an I2C transfer after 1.17 s and not after 5 ms**, in both worlds: the driver counted with
`hal_cycles()`, which stands still while the core sleeps. Repaired.

**CAN with nobody else on the bus.** The real controller goes on trying for ever and never leaves the bus, as ISO 11898
wants it. The simulated one did not hear its own pin and left the bus. Repaired.

**The ROM does not wait until its greeting has left the serial port.** 32 to 76 characters are still to come when `main` begins.
`hal_uart_init()` waits for them now; before, it cut them short.

**RAM after a reset.** The ROM leaves 0x3fc80000 to 0x3fcde3ff as it was, and uses what is above. The linker script keeps the
section `.noinit` below 0x3fccae00, where the ROM begins when it loads over a cable.

**The black box outlives a crash.** `box-flash` writes the box of `firmware/black-box` into the flash, hangs on purpose, is reset by its
watchdog, and reads the box back whole. That write took 44 ms, 77 in the simulation, for the reason below: how long an erasure takes.

**A chip that could be programmed only once.** With `hal_watchdog_start(500)` no second program went in over the USB port: seven attempts
out of seven failed. The computer resets the chip into its loader, but the watchdog of the RTC, which the driver used, does not know that
reset and bit 0.56 s later. In the simulation the chip forgot the setting, and it had no loader. Now it keeps the setting and is thrown out after the same 0.56 s
with the old driver; the new one takes the watchdog of a timer group, which that reset clears. With the new one ten attempts out of ten went in.
If a program switches off the clock of that watchdog, the one of the RTC, which stands behind it, frees the chip after 8 s; that has been tried too.

**A broken program goes on.** A load from an address where nothing is raises no exception: it reads 0. A store to address 0, to the ROM or to the flash is
lost without a word. The simulation reports each of them as a mistake of the program, and let the core take an exception, after which our
driver started the program anew. On the chip nothing does that, so now it only reports, and goes on as the chip does. A jump to nowhere, an
instruction that is none, `ecall` and `ebreak` do raise one, and `mcause` and `mtval` are now those of the chip. A jump into the data
RAM hangs it until the watchdog bites; the simulation raises an exception there. (`crash`, 23 cases.)

**What it draws.** A meter in the cable of a board, `stairs`, three rounds within 0.05 mA of each other; the 0.8 mA that
the board takes without the chip are gone from the numbers. The model has the typical currents of the datasheet for "waits" and "works", and since
this measurement 17.5 nC for each line of 32 bytes that comes from the flash into the cache. Before, a program that reads tables all the time was shown 22 % too frugal.

| | chip | model |
|---|---|---|
| waits in `hal_idle()` | 17.3 mA | 18 mA |
| nothing at full speed, out of the cache | 20.6 mA | 22 mA |
| multiplies | 20.3 mA | 22 mA |
| loads and stores in RAM | 23.2 mA | 22 mA |
| 444 new lines from the flash in a millisecond | 28.4 mA | 29.8 mA |
| toggles eight pins with nothing at them | 22.7 mA | 22 mA |
| UART0 sends at 1 MBd | 20.4 mA | 22 mA |

One chip, one board, one room.

**Turning a wire round.** `hal_half_write()` of 8 bytes at 1 MBd took 6534 or 6535 cycles in 1998 of 2000 runs, 6400 of them the
bits, also while the computer flooded the USB port. It lets go of the wire 6 or 7 cycles after the end was seen, and an answer that
begins with the very end of the stop bit is received whole.

**A black box outlives a hang.** `box` keeps its notes in RAM that a reset leaves alone, with [firmware/black-box](../registry/firmware/black-box/package.nhl).
The chip was made to hang, its watchdog bit, and the box told all five starts of two runs. `nihilo replay` plays that record to the simulated chip: all
commands, levels and starts come at the same moments, and 20000 rounds of multiply and add take 1752 us in both. A thousand
looks at a value that stays took 1690 us on the chip and 3121 us with a value that changes, 1.7 and 3.1 us each. The model is 7 % and 4 % faster there:
a jump right behind the instruction that wrote its register, see below.

**And goes the whole way back.** `box-flash` puts its box into the flash, hangs, and tells after the watchdog what lies there: whole, its sum
right, with four starts in it, over which the RAM had kept it. Storing took 44 ms on the chip and 77 in the model, whose sector is
erased too slowly. `nihilo replay` begins with each of the three starts that came from outside, the bite of the watchdog in one of them, and finds
**nothing that differs**. With a resistor of 10 kohm drawn at the pin that the real board does not have, it says when the two part and
names that resistor. Both are a test, `a_real_chip_does_the_same` in crates/nihilo/tests/replay.rs. The box notes the levels of one pin and the
commands there, no quantity.

## Model and chip side by side

Cycles are those of a core of 80 MHz. What the model took before it was asked is there because other chips of this
repository may be as far off.

| | before | model | chip |
|---|---|---|---|
| load from RAM or from the cache; one more if the next instruction needs it | 2 | 1 | 1 |
| store | 2 | 1 | 1 |
| `j`, `jal`, `jr` | 3 | 2 | 2 |
| branch that is taken | 3 | 3 | 3 |
| one more for any of them that leads to an instruction of 4 bytes across two words | 0 | 1 | 1 |
| `mulh` | 1 | 5 | 5 |
| division: by 0xffffffff, 77, 7, 1, 0 | 1 | 3, 28, 32, 34, 35 | 3, 28, 32, 34, 35 |
| `csrr mstatus` | 1 | 4 | 4 |
| load from and store to a register of a unit | 2 | 4 and 5 | 4 and 5 |
| the line that a full set of the cache gives up | the one not used for longest | the one that came first | the one that came first |
| data across two words | refused | one more | one more |
| a single character until the program knows of it, 9600 Bd | 333 723 | 246 202 | 246 289 |
| a reading of the ADC | 1604 | 1474 | 1473 |
| latest moment at which a receiver may be joined to its pin after the start bit fell, 1 MBd and 115 200 Bd | 0 | 23 and 323 | 17 to 27 and 322 |
| a word of 16 bits over SPI, 100 kHz and 1 MHz | 13 920 and 1512 | 14 948 and 1628 | 14 972 and 1652 |

What was right from the start: the pages of the flash after a direct start, 40 to 200 bytes through a UART from 9600 Bd to 5 MBd,
SPI in all four modes to 40 MHz, periods and widths of PWM from 10 Hz to 100 kHz, `hal_pulses()` to 25 ns, the codes that I2C
gives when nobody answers or a wire is held low, the watchdog of 1000 ms (1.13 s; 1 to 1.25 are promised), `hal_sleep_ms()`, the
reasons of resets, and USB with all its promises.

How even a beat of 20 kHz is, in cycles between two calls of `hal_every()`; 4000 would be perfect:

| `main` meanwhile | model | chip | chip, with the flash as slow as the ROM leaves it |
|---|---|---|---|
| does nothing | 3998 to 4002 | 3998 to 4001 | 3998 to 4002 |
| divides | 3967 to 4014 | 3946 to 4042 | 3946 to 4042 |
| reads constants that the cache does not hold | 3910 to 4132 | 3767 to 4120 | **2358 to 5895** |
| switches interrupts off and on | 3994 to 4010 | 3992 to 4007 | 3992 to 4005 |
| asks for the time | 3982 to 4030 | 3943 to 4056 | 3962 to 4005 |

So code and constants of a control loop belong into the RAM: `HAL_IN_RAM`, and no `const` tables.

## What is still different

- **What instructions take.** Of 93 short sequences in `cost` and `cost-more` 80 take the same to 1 %. The others: a constant from
  flash costs code in flash one cycle more on the chip, since both want the cache; a register of the RTC 24, one of SYSTEM or of the map of interrupts 2, and 4 in the model as for all units;
  the remainder of a division by -3 takes one less, which we cannot explain; code in RAM that loads or stores waits now and then for the same memory, 0.28 cycles each on
  average. `nihilo compare ../records/cost-revision-0.4.txt` in `cost` lists them, and `cost-more` likewise.
- **The rest of a line of the cache**: the core of the chip goes on as soon as the word is there that it waits for. In the
  model, the next lines cost a little more, up to 6 % of a program that never finds what it needs.
- **An erasure** takes 33.5 to 36 ms on this chip. The model takes the 70 ms that the datasheet calls typical, so
  stores are quicker than simulated.
- **Pins.** One that nobody holds reads 2 to 5 % of the range on the chip, and 0 in the model. The converter reads 1 to 5 steps
  of 4095 at a pin driven low. Both pulls at once give half of the supply; the model reports a fault.
- **SPI at 10 to 40 MHz** has up to 7 % longer pauses between words and blocks.
- **I2C with its clock held low** is told of 4 % sooner in the model.
- **USB.** This computer, with Windows 11, fetched 4096 bytes in 32.5 ms. After a reset by the watchdog it noticed the port missing mostly
  at once, but sometimes 1 to 3.4 s later, and what the chip said meanwhile was lost. `world/computer` always notices at once.
  It resets the bus twice when it finds the device: frames 72 ms after the first reset, gone after 61 ms with the second, back after 72 more.
  The simulated one resets once and sends frames after 50 ms. Both ask for data only while a program has the port open. So nothing told the
  driver that a computer had found the device while nobody opened the port, and when that computer switched it off 2.3 s later,
  `hal_usb_given_up()` was wrong. It now counts the attempts, and takes frames for longer than a second after the second one for a sign that all is well.
  Proved on the chip: switched off for 6 s, 2.3 s after it was found and with nobody at the port, it does not give up any more (`asleep-disabled-repaired`).
  That fits what `found` showed since: the same computer is done 0.48 s after its first reset, the second included. A device that never answers it resets four
  times, 0.7 s apart, and then leaves it alone for good, until the chip pulls its plug: `hal_usb_replug()` cures that. `world/computer` gives up after three.

## Deep sleep

`hal_sleep_deep()` was tried with the plug of the port pulled (`sleeps-revision-0.4.txt`, the current over time in `sleeps-current-revision-0.4.csv`):
20 sleeps from 1 ms to 1 s and three of 10 s, all ended in time, and pins, converter, beat and PLL were right afterwards. By the chip's own clock they are 18 to 24
us longer than asked for, the first of a length up to 0.7 ms; by the computer's clock 10 s are 10 ms shorter. The slow oscillator ran at 148.5 kHz.

| Whole board at 5.04 V, asleep | mA |
|---|---|
| pins as a reset leaves them | 1.55 |
| IO3, IO4, IO5, IO7 and IO10 `HAL_ANALOG` | 1.11 |
| all the others as well | 1.11 |
| the chip held in reset, and what its pull-up at EN takes, 0.33 if that has 10 kohm | 0.98 |

So the chip took some 0.13 mA more than one in reset, where the model has 0.145. And two mistakes came to light, both repaired since:

- With its pads off and the pull-up at D+ still on, that computer did not notice that the device was gone, and its open port was dead for good. `world/computer` had
  noticed at once, since our chip had taken the pull-up away with the pads. Now the driver pulls the plug, and stays awake while a computer is there.
- Five inputs with nothing at them took 90 uA each, three times as much as the chip. The model did not count them. Now it does, and the driver switches inputs without a pull off.

The repaired driver on the same chip (`sleeps-repaired`): asked for five sleeps of 1 s with the plug in, it stayed awake and kept the port. Asleep the port went
by itself, and came back by itself. The board took 1.18, 1.16 and 1.14 mA in three sleeps of 10 s with its pins as a reset leaves them. While it waits for a computer, the core
is awake for 709 300 cycles in each second; the model says 620 500.

## The firmware of a whole device on a bare chip

`examples/truth/arm-bare` puts the firmware of `examples/arm-driver`, 16308 bytes, into a board with nothing connected and into the simulation. Every answer to 27
questions was the same, byte for byte, and of one question asked a thousand times a thousand answers were right in both. The time was not: 20.4 ms in the middle on the chip, 0.6 ms in the
simulation, as long as 1 Mohm to 3.3 V stood for "nothing" at the two lines of I2C. With 1 Mohm to ground it is 20.0 ms there as well: the open lines rest low on the board, and each try
to talk to the current monitor waits 5 ms for a clock that does not rise. An open pin has to be asked both ways; no simulation knows which of the two it is.
At 50 questions a second, the pace of LeRobot, the question to the board itself was answered 0 of 50 times on the chip, 44 of 50 in the simulation with the lines low and 50 of 50 with them high.

## The functions of the ROM

`examples/truth/rom` calls some 140 functions of the ROM: strings, 64 bits, single and double precision, checksums, `setjmp()` and
`ets_printf()`. Four rounds on the chip, 205 lines each, were alike (`rom-revision-0.4.txt`), and so are those of the model, but for up to 2 cycles in the times. Before, three things were wrong:

- **The stack lay on variables of the ROM.** The image passed in the simulation and in Espressif's emulator, and hung on the chip after its first word.
  Where the 64 bytes of the USB port are not free the ROM waits, and calls its own delay through a pointer in the last word of the RAM, the first that our stack wrote.
  The stack of `hal.h` now begins below what the ROM keeps, 6 KiB lower, and the model says so if a program writes over that pointer.
  The repaired image ran on the chip, four rounds from beginning to end; the record is of that one.
- **`uart_tx_one_char()` sends to USB as well** while it sends to the serial port. The emulator, whose USB port nobody reads, could not show that.
- **The cycles had been guessed**, from 85 % too few (a division of 32 bits, 442: the ROM divides bit by bit although the core can do it) to 146 % too many.
  `memset()` of 1024 bytes takes 549 from a multiple of 16, and took 583 in an image where the place began 8 bytes behind one.
  Copying is quick with `memcpy()` between whole words, 744 for 1024 bytes, but takes 8221 from an odd address, and `memmove()` always 9245.

## What the ROM hands over, and how others set the chip

`examples/truth/handover` reads the core and the registers of twelve units before anything else runs, then sets three units in the ways that ESP-IDF, Zephyr and
esp-hal set them. It ran after the button, after a reset by the watchdog and after one by the computer, three rounds each; the records differ in nothing that is told here,
and after button and watchdog all registers were the same but the reading of an oscillator. Four things were wrong in the model:

- **The ROM hands over with interrupts on**: `mstatus` was 9, the threshold of the map of interrupts 1, `mtvec` 0x40001d01. The model had them off, and a threshold of 0.
- **A period of 0 in the system timer is no mistake** as long as the comparator is off, and the model said it was. One that is on with it reports once, and then never again, whatever length is loaded: only
  switching it off helps. A comparator that has been off for more than two periods hangs in the same way. Off, it remembers that a period ended and reports it as soon as it is on. A new length for one that is on is that of the next period.
- **The calibration of the slow oscillator repeats itself from the reset on**, says for a moment that it is ready, and has a limit, `TIMG_RTCCALICFG2_REG`. A program that waits for either
  waited forever in the model. The result of a single one has no bit 0 set; the bit that says "ready" stays when the start is taken away.
- **The converter works with `SAR_CLK_DIV` = 1**, where the manual wants 2, and with a fraction whose `DIV_A` is 0, which is none. With a divider of the controller of 16 it took 556, 876, 1196 and 1516 cycles of 80 MHz
  for 0 to 3. In each case some conversions took up to 150 more, and with a divider of 8 or 5 all of them 70 and 50 more than the model has. A fraction of 1/4, 1/2 or 3/4 took as long as one of 1.

Whether the comparator remembers a period of 0 that a program sets for a moment depends on an edge of its clock of 16 MHz between two writes, there and in the model.
Not looked at: what of all this another revision does. The fast oscillator had 20.4 MHz, where the manual says 17.5; the model has the latter.

## What was not asked

Lamps, I2C and CAN with a partner, the converter against a known voltage, the radio, heat, currents with something at the pins. All of it needs a wire
or an instrument.

## How to start a board after flashing

The pins that say how to start are read at power-on and at a reset by the watchdog of the RTC, not at the reset that a computer
asks for. A board that was plugged in with BOOT held, or whose flash was blank, stays with its loader after `esptool`, until
`--after watchdog-reset` (esptool 5) or until it is plugged in again.

## What others measured

We measured none of this: others did, and published it. On 24 December 2026 our models were put under their conditions, and what was wrong was repaired. "Then" is
before that, "now" what the program says since.

| what | measured | then | now |
|---|---|---|---|
| 1 uF for 50 V plugged into a metre of cable at 18 V [1] | 56 V | 18 V; 251 V with the cable's inductance | 37 V our part in 0805, 67 V that in 0603 |
| 10 uF for 50 V plugged into 24 V behind 1 uH [2] | 57 V | 544 V | 90 to 68 V for a cable of 0.05 to 0.22 ohm |
| a via of 0.25 mm with 8.55 A [3] | 44.5 °C | 726 °C, by a rule | 46 °C, solved |
| a track of 0.38 mm with 6 A until it is gone [4] | 2.75 s | 12.4 s | 1.0 s |
| a TO-252 on 19 boards [5] | 30 to 131 K/W | 110 % too much on average | 8 % too little to 22 % too much |
| a SOT-223, 16 layouts in two series [6] | 39 to 136 K/W | 17 and 55 % too much on average | not explained, not repeated |
| nine SO-101 arms, 88 recordings of their goals and angles [7] | the angle comes 127 to 140 ms late | 136 to 147 ms; 0.4 to 1.0° beside the real angle | not repeated |
| a printed cycloidal gear: what arrives of 0.6, of 1 and of 3 to 14 Nm [8] | 14 to 32, 50 to 79, 79 to 98 % | 90 % always | 62, 71, 83 to 88 % |

More comparisons of heat stand in [PHYSICS.md](PHYSICS.md), "Measurements of others", and tests hold them.

**What was wrong**

- **A ceramic capacitor lost its capacitance without end** under voltage, so a plug that goes in with the supply running drove it to hundreds of volts. A
  real one keeps some 5 %. Every part in the catalogue now has a share that stays, fitted to the curves of its maker. Which part rang to 56 V is not said: the
  two that the catalogue has lie on both sides. Against [2] ours still is too high. What a dielectric does above its rating no model here knows.
- **Two laws of thumb were used far from where they hold.** For a via the solved temperature counts today. A track ends at 300 °C, where the board below
  it gives way, and not at the melting point of copper: an estimate, on the safe side.
- **Packages did not say how heat gets out of them.** More than forty now have the resistance between chip and tab, `theta-jb`.
- **The largest acceleration of the servo, register 85, began with 254.** From the factory it is 50, says the documentation of [BAM](https://github.com/Rhoban/bam).
- **The gear had no friction without a load.** Now it has 0.3 Nm, an estimate from the figure in [8]. A small load it still flatters.

**What to remember when you design**

- Copper ordered with 35 um came with 62 to 64 um on tracks of 2.5 mm, 61 to 62 on 5 mm and 42 on 44 mm [9]. A narrow track conducts up to 1.8 times better
  than its drawing says: it is no shunt, and no fuse.
- Of the nine arms nobody says the voltage. Seven fit servos for 12 V, one fits 5 V. The friction of our servo was changed after the comparison.
- A WS2812B took 52.5 mA for white and just under 1 mA when dark [10]. Ours is the newer V6, with 36 mA and 1 uA: older ones empty a battery that ours spares.

**What we looked for and did not find**: an STS3215 on a dynamometer; the cogging of the motor mj5208; the friction of a printed cycloid without a load; the
resistance of an XT30 or XT60, but from shops; noise and linearity of the converters in an STM32G431; how thick the copper is that JLCPCB delivers; curves of our
capacitors by anybody but their maker.

**What can be compared next, without buying anything**: recordings of an STS3215 for 12 V, which BAM's page on actuators names, and the nine arms again with
today's servo.

1. Texas Instruments, [SLLY019](https://www.ti.com/lit/pdf/slly019), 2016: 1.5 uH. The 0.22 ohm are ours: with them its part for 100 V rings to 33 V, as measured.
2. Linear Technology, [AN88](https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf).
3. Brooks, Adam, [Printed Circuit Design & Fab](https://pcdandf.com/pcdesign/index.php/magazine/10604thermal-modeling1602), 2016.
4. Brooks, Adam, [Signal Integrity Journal](https://www.signalintegrityjournal.com/articles/1704-how-do-traces-fuse-melt).
5. ROHM, [64AN140E](https://fscdn.rohm.com/en/products/databook/applinote/ic/power/linear_regulator/to252_thermal_resistance_information_an-e.pdf), 2022.
6. Texas Instruments, [LM1117](https://www.ti.com/lit/ds/symlink/lm1117.pdf), table 9-2, and [AN-1028](https://www.ti.com/lit/pdf/snva036).
7. Users of LeRobot on Hugging Face: `youliangtan/so101-table-cleanup`, `aaronsu11/so101_fruit`, `nikodembartnik/so101_pencil_holder_2`, `Trelis/SO-101-ACT`,
   `RebelDot/single_so101_cubes`, `lsalomme/so101-d1v2-cube-pick-place`, `yuk6ra/so101-onetape-cleanup`, `RoboColosseum/so101-upright-bottle`, `IlyaGusev/so101_pick_gum`.
8. Chi and others, [arXiv 2504.17249](https://arxiv.org/abs/2504.17249), figure 8.
9. Texas Instruments, [SBOA533A](https://www.ti.com/lit/pdf/sboa533).
10. PJRC, [How much current do WS2812 LEDs really use](https://www.pjrc.com/how-much-current-do-ws2812-neopixel-leds-really-use).
