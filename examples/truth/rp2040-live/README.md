# The first real board beside a simulated one

An RP2040 that joins `nihilo dev` over its own USB. It says how warm its chip is, and its light has the colour that somebody orders, for as long as they hold the button of the page. It is written for the RP2040-Zero of Waveshare
and runs on every board with a crystal of 12 MHz; only the light is at GPIO16 there. **No real board has run it yet**, only the simulated one.

What it does not do: it never writes the flash, leaves the regulator alone, runs at 125 MHz and no faster, and drives no pin but that of the light. The program is in the RAM only, and gone when the board is unplugged.

1. **Connect nothing to the pins.** Hold BOOT while you plug the board in. A drive called `RPI-RP2` appears.
2. In this directory:

       nihilo firmware                    # writes build/firmware/rp2040-live.uf2

   Copy that file onto the drive. The drive vanishes, and a serial port appears: `/dev/ttyACM0` on Linux, `/dev/cu.usbmodem...` on macOS, `COM3` or another number on Windows.
3. `nihilo dev --device /dev/ttyACM0`, open the address that it prints, and choose "Real board". It says that the board runs the program of this source, and shows its numbers beside the simulated ones.
4. Type `r`, `g`, `b` or `w` into the text field, then hold the button with the mouse and press Enter: the light has that colour until you let go, or send `0`. On some boards red and green are the other way round.
5. End `nihilo dev`, and hold the simulation against what the board has said:

       nihilo compare build/dev/real/1.jsonl

| It says | |
|---|---|
| `temperature brain.mcu` | the sensor inside the chip, from the typical numbers of the datasheet and a supply of 3.3 V: 1 % of that is 4 degrees, and no two chips have the same sensor: a real one said 17 to 21 degrees on 26 December. The simulated chip stands in a room of 25 °C and does not warm itself |
| `lit` | 1 while the light has a colour |
| `orders` | colours that it has taken |
| `lost` | rows for which it had no room, and the one or two that fell into the moment in which it said who it is |

What may differ, and why, stands in `tolerances.txt`.
