# What to buy for the duck

Everything for one duck, at the prices of 26 December 2026 in US dollars, without shipping and taxes. [purchases.csv](purchases.csv) has the same with order numbers, addresses and
the place in our files that asks for each thing. The screws are those of the [steps with pictures](../inside/README.md), which count them as well, under "All screws". Nobody has built the duck yet, and nothing in this list has been ordered or held
in a hand.

*sure*: `document`, its data sheet or its page gives the measure that counts; `usual`, any of its kind does; `guess`, nobody has tried whether it fits, measure it when it comes. The
shops are such as let a program read their pages, most of them in America. Elsewhere go by the sizes, not by the names.

## Look at this before you order

1. **The main board can be ordered** since the night of 27 December: it has stood the 674 attacks of the long run that makes its files. Until the night before, minus and data were exchanged at its five servo
   sockets. The source is right now; **files for the factory that are older must not be ordered.** Before the first servo is plugged in, measure the five sockets and the cable as the [letter of the board](../../../examples/duck/board/HANDOVER.en.md) says.
2. **The servos: those for 12 V.** STS3215-C018, sold as ST3215 with 30 kg cm. The one for 7.4 V looks the same and is made for 8.4 V at most.
3. **The battery: take a ruler.** Its tray is 72 x 58 x 22 mm, and the pack with its film and wires may not be larger. It needs three cells in series, a protection of its own that opens only
   above 15 A, and an XT30 plug with covered contacts. The one below is exactly as long and as wide as the tray. It has no plug: solder one on, one wire after the other, never both bare at once.
   Of the packs that the searches showed no other fitted with a current that is enough: one opens at 4 A; one of 68 x 55 x 18 mm has a round plug, its current is not known (their pages were
   not opened). Lithium packs seldom travel by post: give these numbers to a seller near you.
4. **The small computer, a Raspberry Pi Zero 2 W with pins (WH), is sold out,** in three shops on that day; one expects it on 1 March 2027. Look for it first. The one without pins does too if
   somebody solders 2 x 20 of them on.
5. **The cables of the servos: straight ones.** Both plugs are 5264-3P, 2.5 mm from contact to contact, and the contact at the cut-off corner of one plug has to be joined to the contact at the
   cut-off corner of the other. Lay a cable flat, without a twist: **one plug then shows its three small windows and the other its ribbed back**, as on the
   [picture of the servo's maker](https://akizukidenshi.com/goodsaffix/STS3215-C018.pdf) (page 8). **If both show the same face, it is a crossed one: it would join data to minus.** Whether a shop calls it "same direction"
   or "opposite" does not settle it. Lay it beside a cable from the box of a servo, which joins servo to servo and so is straight: both must look alike. Surest is a meter from cut-off corner
   to cut-off corner.
   Fourteen are needed. Ten lie in the boxes of the servos, 150 mm long. Two of 300 mm go to the hip yaw servos (230 asked). None of 330 and 370 mm was found: cut a piece out of two of 900 mm
   and solder the wires together, each in its own shrunk tube. The page of these long ones does not say whether they are straight, and all three wires are black: measure and mark them
   first. A crossed one can be saved: change the places of its two outer wires, at the joint or in one plug.
   Whoever would rather crimp takes the housing [Molex 50-37-5033](https://www.digikey.com/en/products/detail/molex/0050375033/WM18874-ND/280419) (0.14 USD) and three contacts 08-70-1040 (0.23 USD each) for each end, and a crimping tool for
   AWG 22 to 28, not priced here.
6. **The heads of the M3x5.** Over the 32 at hip pitch and knee are only 1.74 to 1.94 mm up to the next part. A low round head (ISO 7380) is 1.65 mm high, a cylinder head 3, a pan head 2.3: only
   the first goes in, and with little to spare. The M3x4 in the head want the opposite, a narrow head of 5.5 mm: their recesses measure 5.4, and so do the two M3x8 ahead in the head.

## The list

### Motors

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| bus servo 12 V, 30 kg cm, a disc at both ends | 14 | 1 | 14 | 288.82 | [Waveshare](https://www.waveshare.com/st3215-servo.htm?sku=22414) | document |
| USB adapter that gives each servo its number | 1 | 1 | 1 | 4.99 | [Waveshare](https://www.waveshare.com/bus-servo-adapter-a.htm) | document |
| **sum** | | | | **293.81** | | |

### Power

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| battery, three 18650 in series with protection, 3.5 Ah, 72 x 58 x 21 mm, bare wires | 1 | 1 | 1 | 26.99 | [Liion Wholesale](https://liionwholesale.com/products/3s1p-3-7v-3500mah-18650-battery-with-wires-and-connector-lg-mj1-cell-inside) | document |
| charger 12.6 V 2 A, round plug 5.5 x 2.1 | 1 | 1 | 1 | 6.99 | [Waveshare](https://www.waveshare.com/psu-12.6v2a-5.5-2.1-eu.htm) | document |
| lead XT30 to XT30, 20 cm, AWG 16 | 1 | 1 | 1 | 7.99 | [ProModeler](https://www.promodeler.com/PDR330) | document |
| XT30 plug with covered contacts, for the wires of the pack | 1 | 3 | 1 | 3.99 | [ProModeler](https://www.promodeler.com/PDR330) | usual |
| strap with hook and loop, 20 x 250 mm | 1 | 1 | 1 | 2.99 | [Pyrodrone](https://pyrodrone.com/products/pyrodrone-kevlar-battery-strap-w-woven-rubber-grip-metal-buckle-250x20mm) | document |
| socket 5.5 x 2.1 for a wall, M11 x 1, with nut | 1 | 1 | 1 | 4.81 | [Digi-Key](https://www.digikey.com/en/products/detail/tensility-international-corp/54-00151/9829987) | **guess** |
| round plug 5.5 x 2.1 to solder | 1 | 1 | 1 | 1.25 | [SparkFun](https://www.sparkfun.com/products/11476) | document |
| wire 0.75 mm2, red and black, 0.3 m of each | 1 | - | - | - | - | usual |
| **sum** | | | | **55.01** | | |

### Computer

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| main board of the duck, made to order | 1 | 5 | 1 | 206.15 | - | **guess** |
| Raspberry Pi Zero 2 W with pins | 1 | 1 | 1 | 18.00 | [Digi-Key](https://www.digikey.com/en/products/detail/raspberry-pi/SC0721/24627135) | document |
| microSD card 32 GB | 1 | 1 | 1 | 19.95 | [PiShop.us](https://www.pishop.us/product/raspberry-pi-sd-card-32gb/) | usual |
| socket 2 x 20 contacts, 8.5 mm high, for the Pi | 1 | 1 | 1 | 1.50 | [Adafruit](https://www.adafruit.com/product/2222) | document |
| spacer M2.5, 11 mm, stud 4 mm | 2 | 4 | 1 | 3.29 | [Pololu](https://www.pololu.com/product/2713) | document |
| nut M2.5 | 2 | 25 | 1 | 2.97 | [Pololu](https://www.pololu.com/product/1967) | usual |
| screw M2.5x6 | 2 | 25 | 1 | 1.85 | [Pololu](https://www.pololu.com/product/1968) | usual |
| ST-LINK/V2, writes the program into the board | 1 | 1 | 1 | 25.65 | [Digi-Key](https://www.digikey.com/en/products/detail/stmicroelectronics/ST-LINK-V2/2214535) | document |
| five thin wires with sockets for pins of 2.54 mm | 5 | - | - | - | - | usual |
| **sum** | | | | **279.36** | | |

### Wires

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| servo cable 5264-3P, 150 mm | 10 | 1 | 10 | 0.00 | [with the servos](https://akizukidenshi.com/goodsaffix/STS3215-C018.pdf) | document |
| servo cables 5264-3P, 3 of 300 and 3 of 900 mm | 4 | 6 | 1 | 2.99 | [Waveshare](https://www.waveshare.com/sr-cable-5264-3pin.htm?sku=34322) | **guess** |
| lead with plug PH 2P, 20 cm, for the loudspeaker | 1 | 1 | 1 | 1.06 | [Keszoox](https://keszoox.com/products/jst-ph-2-0mm-2pin-cable) | document |
| lead with plug XH 2P, 30 cm, for the button | 1 | 1 | 1 | 1.82 | [Keszoox](https://keszoox.com/products/jst-xh-2-54mm-2-pin-cable-provided-custom-jst-cable) | document |
| solder and heat-shrink tube of 2 and 4 mm | 1 | - | - | - | - | usual |
| **sum** | | | | **5.87** | | |

### Bearings and screws

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| ball bearing 20 x 32 x 7, 6804-2RS | 3 | 1 | 3 | 23.31 | [VXB](https://vxb.com/products/6804-2rs-bearing-20x32x7-sealed-20mm-bore) | document |
| insert M3, 5.7 mm long, to melt in | 41 | 100 | 1 | 10.99 | [Prusa](https://www.prusa3d.com/product/heat-set-inserts-m3-standard-100-pcs/) | document |
| M3x4 cylinder head ISO 4762 | 28 | 100 | 1 | 9.79 | [Harfington](https://www.harfington.com/products/p-1102186) | **guess** |
| M3x5 low round head ISO 7380 | 56 | 20 | 3 | 3.18 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | **guess** |
| M3x6 low round head ISO 7380 | 20 | 20 | 2 | 2.12 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | usual |
| M3x8 low round head ISO 7380 | 13 | 20 | 1 | 1.06 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | usual |
| M3x8 cylinder head ISO 4762 | 2 | - | - | - | - | usual |
| M3x10 low round head ISO 7380 | 2 | 20 | 1 | 1.08 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | usual |
| M3x12 low round head ISO 7380 | 4 | 20 | 1 | 1.09 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | usual |
| M3x6 countersunk ISO 10642 | 16 | 20 | 1 | 1.17 | [Bambu Lab](https://us.store.bambulab.com/products/m3-flat-head-cap-machine-screws-fhcs) | document |
| M3x10 countersunk ISO 10642 | 8 | 20 | 1 | 1.18 | [Bambu Lab](https://us.store.bambulab.com/products/m3-flat-head-cap-machine-screws-fhcs) | usual |
| M2x6 self-tapping, round head | 66 | 100 | 1 | 5.82 | [Harfington](https://www.harfington.com/products/p-1799693) | **guess** |
| M2x5 self-tapping, round head | 2 | 50 | 1 | 6.64 | [Harfington](https://www.harfington.com/products/p-1046683) | document |
| M2x10 self-tapping, round head | 4 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **guess** |
| M2x12 self-tapping, round head | 6 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **guess** |
| M2x14 self-tapping, round head | 2 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **guess** |
| 2.2x6.5 self-tapping, countersunk | 10 | 100 | 1 | 7.26 | [Harfington](https://www.harfington.com/products/p-1106206) | document |
| M2x4 self-tapping, countersunk | 2 | - | - | - | - | usual |
| M2x3 self-tapping, countersunk | 2 | - | - | - | - | usual |
| **sum** | | | | **74.69** | | |

### Sound and buttons

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| loudspeaker 40 mm, 8 ohm, 2 W, 5 mm high | 1 | 1 | 1 | 4.94 | [Digi-Key](https://www.digikey.com/en/products/detail/pui-audio-inc/AS04008MR-2-LWC80/29263743) | document |
| push button for a hole of 12 mm, closes while pressed | 1 | 1 | 1 | 2.52 | [Digi-Key](https://www.digikey.com/en/products/detail/same-sky-formerly-cui-devices/PB4-M-BK-D-67/28949222) | document |
| instant glue | 1 | - | - | - | - | usual |
| **sum** | | | | **7.46** | | |

### Printing

| thing | needed | sold in | orders | USD | seen at | sure |
|---|---|---|---|---|---|---|
| PLA warm white, kg | 0.727 | 1 | 1 | 17.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | usual |
| PLA charcoal, kg | 0.571 | 1 | 1 | 18.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | usual |
| PLA orange, kg | 0.135 | 1 | 1 | 19.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | usual |
| TPU 95A black, kg | 0.022 | 0.75 | 1 | 29.99 | [Polymaker](https://shop.polymaker.com/products/polyflex-tpu95) | document |
| TPU 95A orange, kg | 0.007 | 0.75 | 1 | 29.99 | [Polymaker](https://shop.polymaker.com/products/polyflex-tpu95) | document |
| **sum** | | | | **116.95** | | |

## What it costs

| | USD |
|---|---|
| **all of it, in the packs in which it is sold, with five boards** | **833.15** |
| the same with one fifth of the boards | 668.23 |
| of this servos, battery and charger; `examples/duck/board/wish.txt` counts them as bought already | 322.80 |
| of this the two things that are tools and may be borrowed: the adapter for the servos, the ST-LINK | 30.64 |

Not in it, for want of a price: M3x8 with cylinder heads, M2x10, M2x12 and M2x14 (3.88 to 9.99 USD for a hundred of one length; the page does not say which costs what), M2x3 and M2x4 countersunk, wires, solder, shrink tube,
glue. Computer and memory card are in it at the price of shops that had none left.

**Left over from the packs:** pairs of XT30 (2), main boards (4), spacers M2.5 (2), nuts M2.5 (23), screws M2.5x6 (23), long servo cables (2), inserts (59), M3x4 (72), M3x5 (4), M3x6 (20), M3x8 (7), M3x10 (18), M3x12 (16), M3x6 countersunk (4), M3x10 countersunk (12), M2x6 (34), M2x5 (48), M2x10 (96), M2x12 (94), M2x14 (98), 2.2x6.5 countersunk (90). Of the filament stay 0.3 kg warm white, 0.4 charcoal, 0.9 orange and nearly all of both TPU. 12 of
the M2x6 and 8 of the M3x6 hold the frame until the shells go on, whose longer screws take their holes. The boxes of the servos hold screws as well, about nine M3 and seven small self-tapping ones each, of a length that no page names: if the small ones are 6 mm long, no M2x6 need be
bought.

## Tools

- a 3D printer with a bed of 220 x 220 mm and 190 mm of height (largest pieces 195 x 195 and 187 high) that can print TPU
- soldering iron, also for pressing the inserts in; side cutter, stripper, a small file, tweezers
- hexagon keys 2 mm (round and countersunk heads M3) and 2.5 mm (cylinder heads M3x4 and M3x8), long and thin; Phillips PH0 and PH1 for the M2, 2.2 and M2.5
- calipers, a multimeter that beeps; a computer, a USB-C cable that carries data, a reader for the card; a stick of 3 to 4 mm for the button LEVEL
- for the [first steps](../first/README.md): a ruler, a pen, a thick flat book, a spirit level or a telephone that has one, and something to set the duck's belly on, at most 7 cm wide and at least 20 cm high
- for the first board, whoever knows electronics: ammeter and oscilloscope ([letter of the board](../../../examples/duck/board/HANDOVER.en.md))

## Measure this when it comes

- servo: the print on it says 12 V; which screws lie in its box, and how long they are
- cables: straight or crossed, each of the long ones
- battery: length, width, height; volts; which wire is plus. Its page names 1.7 A as the usual charging current and our charger gives up to 2: ask the seller
- charger: 12.6 V, plus inside
- M3x5: the head at most 1.7 mm high. M2x6: the head at most 3.8 mm wide. M3x4: the head goes into its recess
- socket of the charger: whether 0.6 mm of rim are enough round a hole of 12.24 mm

## What is not known

- Whether 0.1 to 0.3 mm of air over the heads at hip and knee are enough for a print. Turn each joint by hand before you close its shell.
- How deep the holes in the case of the servo are: 5 mm is an estimate, and the M2x10, M2x12 and M2x14 go 2.5 to 4.0 mm in.
- How thick the wires of the ready-made servo cables are. The board counts on 0.33 mm2 (AWG 22).
- Whether the self-tapping screws of these shops hold in the case of the servo: its maker names their size (PA2.0), not a brand.
- Prices and stock in China: not looked at.
