# Brain

A carrier for a Raspberry Pi Compute Module 5: what walks or grasps with a camera needs a computer that runs
Linux, and between it and the joints a board of one's own.

| What | On the module | Notes |
|---|---|---|
| CAN FD bus `left` | SPI0, GPIO8 to 11, interrupt GPIO25 | 1 and 5 Mbit/s; the 120 ohm of this end are on the board |
| CAN FD bus `right` | SPI1, GPIO18 to 21, interrupt GPIO24 | the same |
| Inertial sensor LSM6DSV16X | SPI3, GPIO4 to 7, interrupt GPIO22 | up to 10 MHz |
| Supply | - | 24 V at `input`, a fuse of 5 A; it works from 15 to 33 V, opens at some 35 V, bears a reversed plug, and makes 5 V, 3 A |
| Stop | GPIO23 reads the line through a buffer, GPIO27 high pulls it down | the button in `halt` ends it in two ways without the module, also when GPIO23 is an output by mistake |
| Console | GPIO14 and 15 | 3.3 V, 115200 baud |
| USB 2.0 | USB_P, USB_N | for writing the module, and as a device of a computer beside it |

The module takes 0.9 A at 5 V when it works, 2.5 A at most. The converter gives both. The six contacts of the socket bear
1.8 A for good.

The cables to the joints are those of `examples/joint24`: CANH, CANL, stop, ground.

**The button of the stop needs two contacts that open when it is pressed**, and four wires, two of each contact:

| `halt` | |
|---|---|
| 1 and 2 | the first contact: 3.3 V go out at 1, and come back at 2 into the line to the joints |
| 3 and 4 | the second one: only while it joins 3 to 4 does the board give 1 its voltage |

Each of them ends the line by itself. So it still ends with one contact that has welded, with solder between any two pins, and with any two of the four wires pinched
together. A bridge from 3 to 4 in place of a second contact takes that away. Nothing tells that one of the two has failed: that is for you to try, step 5 below.

**One source for the stop.** The line of the emergency stop is fed either by this board or by the hub of an arm
(`examples/arm6/hub`), never by both on one cable: with two sources one button is not enough. If the hub does it, `halt` stays
empty here. The same goes for the 120 ohm at the end of the bus.

## First switch-on

1. Without a module: 24 V at `input`, from a supply that is limited to 0.3 A. Measure against a pad GND: 24 V at VIN24 and V24,
   5.0 V at V5, nothing yet at V3V3, for that comes from the module. If it draws more than 0.1 A switch it off.
2. Switch off, press the module into both sockets, screw its cooler on.
3. To write the module: hold `boot`, switch 24 V on, let go, and connect `usb` to a computer on which `rpiboot` runs. Then
   its memory shows up as a drive.
4. Switch off and on. 3.3 V are at V3V3, `lact` blinks, and the console says at 115200 baud what the module does.
5. With the button at `halt` not pressed there are some 3 V between STOP and ground at both plugs, pressed none. Then each contact by itself, now and every few months: pull the
   plug of the button, press it, and measure at the plug from 1 to 2 and from 3 to 4. Both are open, or the button or its cable is done for.
6. The two buses, with the lines below and a joint at the far end. `power` wakes the module after `poweroff`.

## Nothing of ours runs on it

Linux has a driver for every part. In `/boot/firmware/config.txt`, with the overlays that Raspberry Pi
[documents](https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README):

    dtparam=uart0_console
    dtoverlay=spi0-1cs
    dtoverlay=spi1-1cs
    dtoverlay=spi3-1cs-pi5
    dtoverlay=mcp251xfd,spi0-0,oscillator=40000000,interrupt=25
    dtoverlay=mcp251xfd,spi1-0,oscillator=40000000,interrupt=24

`spi0-1cs` instead of `spi=on`: with two selects SPI0 would take GPIO7, which is the clock of SPI3 here, and the kernel
would refuse one of the two.

And then, once for each bus:

    ip link set can0 up type can bitrate 1000000 dbitrate 5000000 fd on

Nobody has tried these lines on a board: the simulation says that the wires are right, not that Linux is.

## What is simulated

The module takes its current, makes 3.3 V and lets go of it, but no program runs on it. In its place `spi0`, `spi1`
and `spi3` of the harness speak on its wires. The scenarios write into the registers of the CAN controllers
what a driver writes. With `nihilo sim --live` they wait for a program on your computer: one line of
hexadecimal bytes is one transfer, and the answer is another line.

## What `nihilo fab` said

On 24 December 2026 it wrote the files:

| | |
|---|---|
| Board | 100 x 80 mm, 4 layers, 91 parts |
| Time | 1 h 50 min on four cores that had other work beside it: the fine simulation of the converter and of the 40 MHz clock is slow. `nihilo sim` takes seconds |
| Scenarios, attacks | 7 of 7 pass, 311 of 311 are survived |
| KiCad on the board | no violation, no open connection, no wrong footprint |
| Test at the factory | finds 22 % of 791 mistakes of the assembly (counted again on 25 December 2026 by `nihilo fab --draft`, with the repaired model of the fuse `Tps26600`; before that 19 % of 783) |
| Price of a device | 135.39 USD if five are made, 115.63 USD if fifty are |

99.35 USD of each price are the module with 2 GB (92.50) and its cooler (6.85), which you buy and put on yourself; the factory's
board is the rest: 36.04 or 16.28 USD. Not in it: shipping, taxes, what gold on the pads may cost more, the supply of
24 V, cables and their plugs, a case, a button for `halt`. The bare boards for fifty are an estimate from a price of 2024.

Since then the stop has got a buffer, clamps and a second way of its own, and the console 1 kohm and a diode in front of each transistor: 109 parts.
`nihilo fab --draft` of 1 January 2027 lays the board out with no connection missing, at 137.71 USD for one of five. The 22 % were counted before
these changes, and nobody has counted since.

`nihilo redteam` of 1 January 2027: 397 attacks, none damages a part, 30 no scenario can judge. What it found before, and what came of it:

- 24 V on a contact of `halt` went through 15 pF of `qstop` to the gates that three transistors share: 16 V there, and 9.0 V at the buffer
  `ears`, which bears 6.5 V. That was the board. 10 nF, `cfence`, hold the gates.
- 24 V plugged in under voltage sent 16 mA through the protection of `imu.CS` and others. That was the harness: what stands for the module drove
  3.3 V into a board without a supply, when a module has none either. It lives from V3V3 now.
- 24 V or 3.3 V on contact 3 of `halt` ran to ground through the button and its cable, up to 30 A, and when they let go the cable threw the gate of `allows` to -37 V, which bears 12 V.
  Contact 4 goes to ground through 10 kohm, `rback`, and a diode holds the wire, `uallow`.
- `mistake` closed with 24 V, though it stands for a pin of the module. It is one now, with the 3.3 V that the module has.

`nihilo fab` of 29 December 2026 broke each part once and found one fault that is dangerous: a bridge between the two contacts of `halt`, which then
were all there were. Pressed, the button opened nothing, and STOP stayed at 3.0 V where 0.8 V after 1 ms are promised. Hence the second contact.

- Two contacts in a row, all four ends at the plug, did not do: a cable has four wires, and where the first touches the last it bridges both.
- As it is now, all that stands around the stop was broken again on 1 January 2027, 85 ways at all moments (`nihilo faults --rounds 2 halt allows ..`): 27 are
  noticed and safe, 53 do no harm, of 4 no scenario tells what they do, none is dangerous. One took too long to decide: `halt.P4 open`, which is to
  the board what an open contact is.
- Not judged on 29 December, for they took too long: `buck.SW`, `gate.RTN` or `low.GND` open, `OSC1` of each of the two CAN controllers at ground, and `osc.GND` at `osc.OUT`.
- Second faults and the rest of the board were not tried with the new stop.

**There is no package for the factory yet.** `nihilo fab` has not come to its end with this board; the table above is about the board of
24 December.

The warnings that stand are printed at each run; the ones that matter are below.

## What nobody has checked

- No board has been made and nothing on it was measured, no impedance and no temperature.
- The impedance of the USB pair is calculated from the build of the board. The factory does not control it on a board
  that is ordered like this one.
- Whether the data rate of 480 Mbit/s gets through: length, impedance and plane are as they should be, eyes are not
  calculated.
- The radio of a module that has one. The board keeps copper from below the antenna, and nothing more.
- The clamps on the bus and at the socket are those of their datasheets; a spark into ground needs a real device.
- A spark of 8 kV into the console, either way round, leaves 5.4 V at the gates behind it, which bear 20 V, and 33 V from drain
  to source, which bear 50 V; 24 V on its two lines do no harm. That is calculated.
- How warm the module gets with its cooler is an estimate, since the maker gives no thermal resistance: 82 C of 85 C
  allowed, in a room of 40 C and at 0.9 A. That is a margin of 3 C. When it works harder or the room is
  warmer Linux slows it down; plan for moving air then.
- The sensor gets 11 K warmer than the room when the device works hardest, by calculation: what it says about temperature
  is too high by that much.
- The diode `catch` of the converter gets 108 C of 125 C allowed, in a room of 40 C, by calculation.
- Copper with 33 V between it lies 0.15 mm apart at six places, where 0.3 mm are advised (P011). The factory can make it, but a
  hole in the mask and dirt could join it.
- What a long cable does when it is plugged in under voltage. The fuse, the clamp and the switch behind the plug are there for it.
- The test of the factory found 22 % of the mistakes that assembly makes, for no program of ours runs on the board. Put a
  module on each one and let Linux speak to both buses and the sensor before it goes into a robot.
- What Linux does with the other pins. `nihilo redteam mad` needs a firmware of ours and does not run on this board; the
  scenario `overruled` drives the one pin that listens to the stop. Two faults at once were not tried.
- No joint listens to the stop of this board in a simulation: that takes the whole machine.

## A brain that looks

`look` is the smallest machine that looks for itself: a camera on a bus servo, a table and a cup, and `look.py`, which turns the camera to the cup. `nihilo dev` in `examples/brain/look` and
`python look.py` beside it, on any computer; `nihilo explain dev` goes through the program. It needs no board of this directory: camera and servo hang on the computer itself, the servo on the
supply and the wire of `examples/arm6/hub/alone/bench`. In the simulation the bytes for the servo go there as text, for that is what the node on its wire reads; a converter from USB takes them as they are.
