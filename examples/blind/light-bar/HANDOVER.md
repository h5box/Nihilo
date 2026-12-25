# Your light bar: what you get, and what is left for you

**What it is.** A white bar of 12.0 x 2.9 x 1.2 cm that stands upright on the monitor: twelve lights in a row, your ESP32-C3-MINI-1 inside, and one USB-C
socket at the end for everything. **So far it exists in a computer only;** there its real program passed 10 situations and 170 kinds of mishap.
`device/build/view.html` shows it, still without the cap of step 6 and therefore 11.4 cm long.

**What it costs.** 8.96 dollars each for 40, by the public price lists of the factory; 6.21 with your own radio modules. Shipping (about 1 dollar each), customs,
cables and the drying of the parts come on top.

**How your IT person uses it.** The bar is a serial port ("USB Serial Device (COM..)" on Windows, `/dev/cu.usbmodem..` on a Mac, `/dev/ttyACM0` on Linux): no
driver, any baud rate. One line of text goes out, one line comes back, always:

| line | what happens | answer |
|---|---|---|
| `red` | all red; also `orange yellow green cyan blue purple pink white` | `ok red 100` |
| `green 30` | green with 30 % of the light | `ok green 30` |
| `#ff8000 50` | any colour, written as on a web page | `ok #ff8000 50` |
| `3 blue`, `1-6 red` | light 3 or lights 1 to 6 only; light 1 is at the cable | `ok 3 blue 100`, ... |
| `off` | dark | `ok off` |
| `purpel`, ... | nothing changes | `error unknown colour`, ... |

- Repeat the line every 10 seconds: after 30 without one the bar goes dark, as it does when the laptop sleeps or the cable is pulled. It stays dark until it is
  told again.
- Keep the port open. Skip lines that begin neither with `ok` nor with `error`: the chip says a few words when it starts. No answer within a second? Send the
  line again; if that does not help, replug the cable.

**What is left for you**

1. **Try the program today** on a ready-made board whose USB-C socket leads straight to the same chip, such as the Seeed XIAO ESP32C3 (about 5 dollars), loaded
   as in step 5. It answers like the bar and shows whether your laptops get along with it, asleep as well.
2. **Order 5 boards first** (about 114 dollars), then 40. `device/build/fab/order.md` leads through it field by field; write 5 where it says 40, the files are the
   same. Its step 6, how the parts lie, matters most. To have your own modules used, ask the factory first.
3. **Print** `base`, `lid` and `solids/AntennaCap` from `device/build/fab/mechanics` in white PETG, 20 g a bar.
4. **Buy** for each bar 3 screws M2 x 8 mm (flat round head), a USB-C data cable, removable sticky tape.
5. **Load the program:** `esptool --chip esp32c3 --after watchdog-reset write-flash 0x0 lightbar.bin` (esptool 5; the file is in `device/build/fab/firmware`). Then
   send `red`, `green` and `blue`: all twelve lights must follow, with the plug either way round.
6. **Put it together:** board into the base, lid on, screws from below. The tip of the radio module looks out opposite the socket: glue the cap over it, to the
   half with the screw heads only. Tape the bar to the monitor, its lights towards the door.

**Where I decided for you**

- "30" is brightness in percent. Every line counts as a sign of life, also one that was not understood.
- The lights run at less than half of what they could. All white the bar takes 82 mA, dark 21. A chip limits them: even with a broken light and next year's radio
  it stays below half an ampere (498 mA).
- New programs go in as in step 5, into the closed bar. If a bad one blocks that, hold the button behind the small hole with a paper clip while you plug in. Next
  year's program must keep USB at IO18 and IO19; the lights take their data from IO10, and current while IO3 is high.

**What nobody has tried yet**

- The program on a real chip with a real laptop, and loading it over the cable: I could show only the restart.
- A sleeping laptop: in the simulation it is simply gone. The bar still takes 21 mA then, where USB wants 2.5: a few percent of a battery in a night.
- The radio: its supply is proven in the simulation, its reach is not. If that is poor, turn the bar upside down, away from the metal of the monitor.
- The looks: the lights lie 4 mm deep in their holes and are seen from the front and up to 45 degrees aside. The button, the fit of the printed parts, the tape.
- Number and price of part U4 (TPS2553DBVR), from a price comparison: check both before you pay.
