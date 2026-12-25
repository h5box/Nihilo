# What the chip said after docs/TRUTH.md was written

To be worked into docs/TRUTH.md by `esp32`. The records lie in `examples/truth/records`.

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

## Crashes, and the watchdog that no longer keeps programs out

`examples/truth/records/crash-revision-0.4.txt`, 25 December 2026. The driver of 37269646 lets a computer load a new program: ten times out of ten over a firmware with a watchdog of
500 ms, where the driver before had failed seven times out of seven. A program that hangs is freed after the time that was asked for, and the port stays; if the clock
of that watchdog is off, the one of the RTC frees it after eight seconds.

The chip is more patient than our simulator: a store to address 0 and a load from nowhere raise nothing on it, they are lost, or read 0. The simulator stops there and
says where, which a program should be glad of, but a real device goes on.

## The functions of the ROM

`rom-revision-0.4.txt`, 25 December 2026: `examples/truth/rom` of b7218833d (`claude/nihilo-esp32`) with one line more, four rounds one after the other, 205 lines each and all alike. **Every line with a name and a value is what the
simulation gives** (`nihilo compare`): strings, 64 bits, single and double precision, checksums, `setjmp`. The lines of `prints()` have not been laid beside anything yet. The cycles were estimates, here are the real ones: the model is from 85 % below to 146 % above them.

**The image as it was handed over hangs on the chip, after `begin`.** It passes in the simulation and in Espressif's emulator. The ROM prints to USB one character at a time; when the 64 bytes of the endpoint are not free it waits, up to 5000 times 1 us, and calls
`ets_delay_us()` through the word at 0x3fcdfffc (`ets_ops_table_ptr`, 0x3ff1b788 in the chip's own bootloader). That is the first word that the stack of our start-up code writes, so the ROM jumps to nowhere (0x4004c90c is the jump). Neither simulator makes the ROM wait there,
so neither saw it. With `*(volatile uint32_t *)0x3fcdfffc = 0x3ff1b788;` at the start of `work()` everything runs. Between 0x3fcdffd0 and there stand five more pointers of the ROM. To be done: the model lets the printing to USB wait until the computer has fetched the bytes, and refuses a call of
the ROM through a word that the program has written over; the test gets the line.
