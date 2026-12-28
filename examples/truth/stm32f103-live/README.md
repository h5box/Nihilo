# An STM32F103 beside a simulated one, with nothing but a serial cable

A small board with an STM32F103C8T6 that joins `nihilo dev` over the first serial port of the chip. It says its supply, and its light at PC13 shines for as long as somebody holds the button of
the page. **No real board has run it yet**, only the simulated one, and the boot loader of the chip was played by a program written after ST's notes AN3155 and AN2606.

What it does not do: it never writes the flash, erases nothing and changes no protection; what the board could do before is still there. It drives no pin but that of the light and that of the serial
port. The program is in the RAM only, and gone when the board is unplugged.

You need the board with its two jumpers, its own USB cable for the supply, a USB serial module with the pins TXD, RXD and GND, and three single wires. If the pin headers lie beside the board, solder
two of them, with nothing plugged in:

- **the block of 2 x 3 pins for the jumpers.** They are two lines of three, one line for BOOT0 and one for BOOT1: a jumper
  joins the pin in the middle with that beside the 0 or that beside the 1.
- **the long row in which A9, A10 and G stand.** On most boards that is one side, B12 to B15, A8 to A15, B3 to B9, 5V, G, 3.3; read the names on yours. The other long row and the four pins at the end
  are not needed.

Then look at both sides against the light: no drop of solder may join two pins, above all not 5V, G and 3.3 beside each other.

1. **Unplug everything.** The jumper of BOOT0 goes to 1, that of BOOT1 stays at 0. Some boards write B0 and B1, or PB2 for BOOT1.
2. **The module gives 3.3 V?** Plug in only the module and measure from GND to its TXD: about 3.3 V is right. If it is about 5 V look for a jumper or a bridge that chooses 3.3 V. PA9 and PA10 bear 5 V
   (DS5319 table 5), but nothing here needs it. Unplug the module.
3. Three wires, and no more:

   | pin of the module | goes to the board | |
   |---|---|---|
   | GND | G | first of all |
   | TXD | A10 | what the module says, the board hears |
   | RXD | A9 | and the other way round |
   | 5V, 3V3 | **nothing** | the board has its supply from its own USB, and two supplies fight each other |
   | RTS, CTS, DTR if there are any | nothing | |

   Look at each wire once more before anything is plugged in, and unplug both USB cables before one is moved.
4. Plug in the board, then the module; later unplug the module first. So its TXD never feeds a board without a supply. The light of the board may do anything.
5. In this directory, with the port of the module (`/dev/ttyUSB0` on Linux, `/dev/cu.usbserial...` on macOS, `COM5` or another number on Windows):

       nihilo dev --device COM5 --load

   When it asks for it, press the reset of the board. It asks the chip who it is, writes the program into its RAM, reads it back and starts it. A chip with another number gets nothing.
6. Open the address that is printed and choose "Real board". It shows the supply beside the simulated one. Type `1` into the text field, hold the button with the mouse and press Enter: the light
   shines until you let go, or send `0`.
7. End `nihilo dev`, and hold the simulation against what the board has said:

       nihilo compare build/dev/real/1.jsonl

**Back again**: unplug the module, then the board, and the jumper of BOOT0 goes to 0. At the next plug the board does what it did before.

| It says | |
|---|---|
| `volts V3V3` | the supply, measured by the chip against its own reference, which is good to 3.4 % (DS5319 table 12) |
| `lit` | 1 while the light shines |
| `orders` | how many it has taken |
| `lost` | rows for which it had no room |

**If the boot loader does not answer**: the reset has to be pressed after BOOT0 has gone to 1; TXD and RXD may be the wrong way
round. Many chips with this name are made by others than ST: such a one may say another number or have another boot loader, and is refused before anything is written.
