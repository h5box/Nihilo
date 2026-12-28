# The first thing that moves

A ring of eight lights of the kind WS2812, and then a small hobby servo of the kind SG90, at an RP2040: both obey the page of `nihilo dev` for as long as a person holds the button there. **The ring comes first**: it does not move, and shows whether everything else
works. It is written for the RP2040-Zero of Waveshare, and runs on every board with a crystal of 12 MHz
that has 5 V, 3.3 V, GND, GPIO0 and GPIO29 at the edge; only the light of the board is at GPIO16 there. **No real board, ring or servo has run it yet**, only the simulated ones.

What it does not do: it never writes the flash, and it is gone when the board is unplugged. It drives three pins: the servo's signal, the ring and the light of the board.

| | |
|---|---|
| Pulses | 50 in a second, only while somebody holds the button **and** has said where to since they pressed it. The light of the board is green meanwhile |
| They end | with the button, 0.3 s after the last sign of the computer, and with the program if it hangs: each pulse has to be asked for anew |
| How far | 1.45 to 1.55 ms at first. `wide` allows 1.2 to 1.8 ms until the board is unplugged, or until `narrow`. More does not leave the computer, the program refuses it, and it could not make a pulse of 2.1 ms if it wanted to |
| How fast | 5 us from one pulse to the next, 0.25 ms in a second |
| When it is switched on | nothing moves, and the ring is dark |
| The ring | dark while nobody holds the button. No light gets more than 16 of 255 of a colour, and all eight together are told no more than 40 mA, whatever is asked for |

Without pulses an analog servo stops holding its place and turns off, says [Pololu](https://www.pololu.com/blog/17/servo-control-interface-in-detail); some digital ones hold the last place. The label of this one says ANALOG. So whoever lets go of the button lets go of the
shaft: it stands, and can be turned by hand. **The first pulse after that is not slow**: the servo hurries to it from wherever its shaft stands, as fast as it can.

## First the ring

1. **The board is unplugged from USB, and stays so until all three wires are where they belong.**

   | Wire of the ring | goes to | |
   |---|---|---|
   | GND | GND | |
   | 5V, VCC or `+` | **3V3**, not 5V | why stands below |
   | DI, DIN or IN | 29 | GPIO29. If the ring has DO or OUT as well, nothing goes there |

   The pads 5V, GND, 3V3 and 29 are neighbours: look at each wire once more. The 5 V come straight from the socket, without a fuse. Only the ring of eight: one of 24 is not for this supply, see below.
2. If there is a meter, plug it between the computer and the cable. Hold BOOT while you plug the board in, now and each time: without it the board runs whatever is in its flash, and nobody knows what that does to the pins. A drive called `RPI-RP2` appears.
3. In this directory:

       nihilo firmware                    # writes build/firmware/rp2040-servo.uf2

   Copy that file onto the drive. The drive vanishes, and a serial port appears: `/dev/ttyACM0` on Linux, `/dev/cu.usbmodem...` on macOS, `COM3` or another number on Windows. The ring stays dark.
4. `nihilo dev --device /dev/ttyACM0`, open the address that it prints, and choose "Real board".
5. Click into the text field and type `red`. **Then** hold the button with the mouse, and press Enter: all eight are a dim red until you let go. In the same way `green`, `blue`, `white` and `dark`. If red and green are the other way round, or blue is weak, that is worth writing down.
6. `1500`: one or two lights in the middle of the ring. `1550`, then `1450`: they move on by one light and a half, in half a second. This is the pulse that the servo will get.

## Then the servo

**Nothing is put on its shaft but the small horn that shows where it is, no load, and no finger near it.**

1. **Unplug the board.** The ring stays where it is. The plug of the servo has another order than the pads, so take three single wires:

   | Wire of the servo | goes to | |
   |---|---|---|
   | brown | GND | the same as the ring's: a breadboard joins the two |
   | red | 5V | never to 3V3: that is where the ring is |
   | orange | 0 | GPIO0 |

2. Plug the board in with BOOT held, and copy the same file as before. The servo may twitch once when it gets its supply. Then it does not move.
3. Type `1500`, hold, Enter. The horn goes to the middle, at once, and holds. Let go: the ring is dark, and the servo is free.
4. `1550`, then `1450`, then `1500`. The horn turns by some degrees each time. Which way, and by how many, no document says for certain: 5 degrees or 9 from the middle, and a photograph of each place tells.
5. Only if all that went as it should: `wide`, then `1200` and `1800`. If it hums or stops before the end, let go: that is where its own stop is.
6. **Unplug the board before a wire is moved.**

If anything is not as it is written here, let go of the button. If that does not help, pull the plug.

`free` ends the pulses while the button is held. Whatever was said and done is in `build/dev/real/1.jsonl`:

    nihilo compare build/dev/real/1.jsonl

## Whether the supply is enough

The 5 V pad is the contact of the USB socket itself, with neither a diode nor a fuse between ([schematic](https://files.waveshare.com/upload/4/4c/RP2040_Zero.pdf), Type-C and P1).

| What takes it | mA | from |
|---|---|---|
| Board, running, with USB | 25 | measured on 26 December, `../records/rp2040-current-silicon-b2.txt` |
| Ring, dark | 8 | 1 for each light, an estimate |
| Ring, as bright as this program makes it | 38 | the same, and 16 of 255 of 20 mA for each colour of each light, the most that is said of the older kinds; 12 mA in the [WS2812B-V6](https://www.world-semi.com/downloads/datasheets/en/ws2812b-v6-1.0.pdf) |
| Servo at rest | 10 | a [seller of an SG90](https://protosupplies.com/product/servo-motor-micro-sg90/), who measured |
| Servo while it moves | 100 to 250 | the same |
| Servo when it is blocked | 360 | the same. `servo/sg90` has 700 for this one, reckoned from its torque: an estimate, for its seller names none |

At full brightness eight lights take 290 mA of the newest kind and 480 mA of the older ones, and 24 of them 0.86 to 1.44 A: that is why the program does not let them, and why the ring of 24 needs a supply of its own.

A port of USB 2 gives a device 500 mA. Moving without a load stays below that: 313 mA with the ring. Blocked it may be 763 mA. So may the first moment of each start, because a motor that stands takes what a blocked one takes; how long that lasts nobody has measured here,
tens of milliseconds are an estimate. Most ports bear that, and a port may also switch off. The simulated one does when something holds the servo fast: the board is gone then, and the servo free.

The servo wants 4.8 V at least. At the plug of this board there were 5.035 V with 25 mA. With 0.5 ohm for a thin cable of 1 m, its contacts and the three wires, an estimate:

| | mA more | V at the servo | if the port gives only the 4.75 V that USB allows |
|---|---|---|---|
| moves | 250 | 4.91 | 4.61 |
| blocked, small number | 360 | 4.86 | 4.56 |
| blocked, large number | 700 | 4.69 | 4.39 |

Below 4.8 V nobody promises anything: it is slower and weaker, which does not matter to a horn. The board itself bears far less: its regulator makes 3.3 V of 3.4 V as well, at so little current. So a sagging supply does not restart it; a port that switches off does.
Then the serial port is gone, the program with it, and the servo is free. **If the port comes back by itself the board runs what is in its flash**, and nobody knows what that does to the pins: unplug it. Take a short, thick cable, and a port of the computer itself instead of a hub without a supply of its own.

If the board vanishes when the servo starts, the servo needs a supply of its own, 5 V and 1 A or more. With everything unplugged: **red goes to the plus of that supply and no longer to the board; brown to its minus, and from there a wire to GND of the board; orange stays.**
Never join the plus of two supplies: the 5V pad leads straight into the computer.

## Why the ring is at 3.3 V

The chip says 3.3 V for a 1. What a light takes for a 1 is a part of its own supply:

| Supply of the ring | WS2812B-V6, 0.55 of it | the older kinds, 0.7 of it |
|---|---|---|
| 5 V | 2.75 V: enough | 3.5 V: **not enough** |
| 3.3 V | 1.8 V | 2.3 V: enough |
| 5 V less a diode, 4.3 V | 2.4 V | 3.0 V: enough, with little to spare |

Nobody can see on the ring which kind it is. So it hangs at 3V3, without any other part, as the light of the board itself does. What that costs: 3.3 V is less than the 4.5 to 5.5 V at which an [older datasheet](https://www.cl.cam.ac.uk/teaching/1516/ECAD+Arch/files/pcb/WS2812B.pdf) has everything measured, and the least that the V6 bears, so that no document promises that they work. Green and
blue are weaker there, and the colours may differ from one light to the next. The regulator of the board bears it: 38 mA and the chip make 0.11 W in it, of 0.4 W.

If lights stay dark or show what nobody asked for: unplug, and put a diode such as a 1N4007 between 5V and the ring, its line to the ring. If that is not enough either, it takes a chip that makes 5 V of 3.3 V, a 74AHCT125 for example.

## What there is to compare

The servo does not say where it is, so the numbers on the page are what the program has asked for, and no more. Nor does the ring.

| It says | |
|---|---|
| `pulse` | how long the last pulse was, 0 if there is none |
| `target` | the pulse that it goes to, 0 if none |
| `orders`, `refused` | what it has taken, and what not |
| `lost` | rows for which it had no room |

What a person can measure beside it:

- **The angle** of the horn at 1450, 1550, 1200 and 1800, from photographs taken from straight above. Common tables have 180 degrees for 0.5 to 2.5 ms, and others for 1 to 2 ms: 9 or 18 degrees for 0.1 ms.
- **The time** from 1200 to 1800, from a film in slow motion. The program takes 120 pulses, 2.4 to 2.5 s, far more than the 0.12 s for 60 degrees that the seller names. So the film says whether
  the servo follows, not how fast it could be: that shows only the jump at the very first pulse, the third step.
- **The current** at the meter: with the ring dark and in each colour, then with the servo at rest, while it holds, while it moves, and the highest number.
