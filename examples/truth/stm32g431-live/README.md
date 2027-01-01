# An STM32G431 beside a simulated one, over the one USB cable of its board

All joints of this repository run on this chip. ST's board NUCLEO-G431RB carries it together with a debugger, so nothing has to be soldered and no jumper moved: the board joins `nihilo dev` over
the serial port of its debugger, says the reference voltage of its converters, and its green light LD2 shines for as long as somebody holds the button of the page. **No real board has run it yet**, only
the simulated one. The command below has been run by OpenOCD 0.12 against a debug port that a program plays, over JTAG: no chip and no ST-LINK were there.

What it does not do: it never writes the flash and changes no option of the chip; the program that came with the board is still there. It drives no pin but that of the light and that of the serial port.
The program is in the RAM only: a press on the black button or unplugging ends it.

You need the board, a USB cable, and [OpenOCD](https://openocd.org) 0.12 or newer. The jumpers stay as they were delivered.

1. Plug in the board. In this directory:

       nihilo firmware

   It writes the program and prints the command that puts it into the RAM, `openocd ...`. Run that. It stops the chip, writes the RAM, reads it back and lets it go; if a byte is another one it ends
   with an error, and nothing is started. `not enough working area available` is no error: it gets none, so that nothing but the program is in the RAM.
2. The debugger is a serial port as well: `/dev/ttyACM0` on Linux, `/dev/cu.usbmodem...` on macOS, `COM3` or another number on Windows.

       nihilo dev --device /dev/ttyACM0

3. Open the address that is printed and choose "Real board". Type `1` into the text field, hold the button with the mouse and press Enter: the light shines until you let go, or send `0`.
4. End `nihilo dev`, and hold the simulation against what the board has said:

       nihilo compare build/dev/real/1.jsonl

| It says | |
|---|---|
| `volts VREF` | the voltage at VREF+, measured by the chip against its own reference. The jumper JP8 as it is delivered takes it from a source of its own with 3.25 V, not from the supply ([UM2505](https://www.st.com/resource/en/user_manual/um2505-stm32g4-nucleo64-boards-mb1367-stmicroelectronics.pdf) 7.6.3) |
| `lit` | 1 while the light shines |
| `orders` | how many it has taken |
| `lost` | rows for which it had no room |

The board has the chip in a package of 64 pins, the simulated one has the same silicon in one of 48. The program runs from the oscillator inside the chip, which is off by 1 % or so: the crystal of
the board is not used.
