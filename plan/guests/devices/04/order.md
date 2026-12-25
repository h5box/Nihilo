# How to order solesense 0.1.0

This sheet orders finished boards at JLCPCB (jlcpcb.com): the factory makes the boards and puts
the parts on. Take the steps in turn. Nothing is bought before the step *Pay*. Rules and prices
are those of 2026-12-23. The page may call a field a little differently; go by the meaning then.

**Has nobody held a board of this version in hands yet? Then order 5 first.** Write `quantity 5`
and `cost 25USD from 10` into `limits` of the source, run `nihilo fab` again and use the new
sheet. A mistake costs 5 boards then, not 10. The 5 come to about 172 USD together, without
shipping and taxes.

| in short |  |
|---|---|
| boards | 10 of 92 x 48 mm, for 10 devices |
| parts | 158 on each board, of 50 kinds, on the component side |
| service | Economic (parts on one side, all of them allowed there, on a board it takes) |
| bill | about 249 USD, without shipping, customs and taxes |

## 1. Upload the board

Open <https://cart.jlcpcb.com/quote>, sign in, and add the file
`electronics/solesense-gerber.zip` as it is. The page reads layers and size from it and must
come to **4 layers** and **92 x 48 mm**. Then open the viewer on the page and compare:

| where | what to see |
|---|---|
| order of the copper | `.GTL`, `.G1`, `.G2`, `.GBL`, from the top down |
| solder side | the test points TP1, TP2, TP3, TP4, TP5, TP6 are blank metal, not covered |
| holes for screws | 4 of 3.2 mm |
| slots | 2 at SW1, 2 at SW2 |
| outline | one closed line, corners rounded with 3 mm |

## 2. Choose the board

Choose this, and leave every field that is not in the table as it is.

| field | choose |
|---|---|
| Base Material | FR-4 |
| Layers | 4 |
| Dimensions | 92 x 48 mm |
| PCB Qty | 10 |
| Different Design | 1 |
| Delivery Format | Single PCB |
| PCB Thickness | 1.6 mm |
| PCB Color | Green |
| Silkscreen | White |
| Material Type | FR4 TG135 |
| Surface Finish | **LeadFree HASL**. The page comes with OSP, which is wrong here |
| Outer Copper Weight | 1 oz |
| Inner Copper Weight | 0.5 oz |
| Stack-up, or impedance control | no requirement. That is JLC04161H-7628, which this board is made for |
| Via Covering | Tented |
| Min via hole size/diameter | 0.3 mm / (0.4/0.45 mm) |
| Mark on PCB | Remove Mark |
| Electrical Test | Flying Probe Fully Test |

Leave the remark for the board (*PCB Remark*) empty: orders with a remark wait longer.

## 3. Switch on the assembly

Boards and parts are ordered together, so do not pay yet. Further down on the same page, switch
**PCB Assembly** on and choose:

| field | choose |
|---|---|
| type of assembly | **Economic** |
| side | Top Side |
| how many boards get parts | 10 |
| tooling holes | added by the factory |
| *Confirm Parts Placement* | **Yes**. You see the final placement before anything is soldered. It costs 0.45 USD |

Leave the remark for the assembly empty. The factory drills two or three holes of 1.15 mm of its
own, where there is room, to hold the board.

Press *Confirm*. The page shows both sides of the board once more; go on with *Next*.

## 4. Upload the two lists

| the page asks for | file |
|---|---|
| BOM, the list of parts | `electronics/solesense-bom.csv` |
| CPL, the list of places | `electronics/solesense-cpl.csv` |

Press *Process BOM & CPL*. The two files belong together: who changes one by hand has to change
the other.

## 5. Compare the parts

The page lists the parts it has found. There must be **50 rows, every one ticked**. What is not
ticked stays off the board, and nobody asks again.

| part number | part | on a board | designators |
|---|---|---|---|
| C14663 | 100nF | 12 | C1, C8, C12, C16, C17, C21, C24, C29, C51, C52, C53, C54 |
| C15850 | 10uF | 5 | C2, C7, C13, C14, C15 |
| C15849 | 1uF | 7 | C3, C4, C5, C6, C25, C27, C28 |
| C1647 | 18pF | 2 | C9, C10 |
| C98192 | 4.7uF | 1 | C11 |
| C1622 | 47nF | 1 | C18 |
| C1588 | 1nF | 7 | C19, C20, C22, C35, C39, C43, C47 |
| C53987 | 4.7nF | 2 | C23, C26 |
| C13832 | 1uF | 2 | C30, C31 |
| C1664 | 330pF | 4 | C32, C36, C40, C44 |
| C14858 | 100pF | 8 | C33, C34, C37, C38, C41, C42, C45, C46 |
| C28233 | 100nF | 1 | C48 |
| C38523 | 12pF | 2 | C49, C50 |
| C1779 | 4.7uF | 1 | C55 |
| C81598 | 1N4148W | 4 | D1, D3, D5, D7 |
| C85364 | SRV05-4-P-T7 | 4 | D2, D4, D6, D8 |
| C14996 | 2A | 1 | D9 |
| C2286 | KT-0603R | 2 | D10, D11 |
| C19077590 | SMBJ40CA | 6 | D12, D13, D14, D15, D16, D17 |
| C48467 | 0451005.MRL | 1 | F1 |
| C3029379 | WAFER-GH1.25-4PWB | 4 | J1, J2, J3, J4 |
| C19268030 | XT30PW(2+2)-M.G.B | 2 | J5, J6 |
| C167883 | 22uH | 1 | L1 |
| C20917 | AO3400A | 5 | Q1, Q2, Q3, Q4, Q5 |
| C23178 | 470k | 8 | R1, R2, R9, R10, R17, R18, R25, R26 |
| C25804 | 10k | 14 | R3, R4, R11, R12, R19, R20, R27, R28, R33, R34, R41, R42, R56, R59 |
| C17958 | 22R | 9 | R5, R6, R13, R14, R21, R22, R29, R30, R54 |
| C25803 | 100k | 12 | R7, R8, R15, R16, R23, R24, R31, R32, R37, R46, R48, R57 |
| C17928 | 1R | 3 | R35, R60, R61 |
| C22935 | 1M | 1 | R36 |
| C23212 | 6.8k | 2 | R38, R58 |
| C22843 | 1.5k | 1 | R39 |
| C25819 | 47k | 3 | R40, R50, R55 |
| C31850 | 22k | 1 | R43 |
| C21190 | 1k | 2 | R44, R45 |
| C22978 | 3.3k | 1 | R47 |
| C22809 | 15k | 1 | R49 |
| C23162 | 4.7k | 2 | R51, R52 |
| C17901 | 100R | 1 | R53 |
| C393937 | SK12D07VG4 | 2 | SW1, SW2 |
| C28186 | ADS1256IDBR | 1 | U1 |
| C90665 | LMR16030PDDAR | 1 | U2 |
| C132227 | TJA1042T/3/1J | 1 | U3 |
| C544399 | TPS26600PWPR | 1 | U8 |
| C165132 | LP5907MFX-2.5/NOPB | 1 | U9 |
| C404027 | TLV75533PDBVR | 1 | U10 |
| C529355 | STM32G431CBT6 | 1 | U11 |
| C28927 | TMP112AIDRLR | 1 | U12 |
| C2682775 | 8MHz | 1 | Y1 |
| C13738 | 16MHz | 1 | Y2 |

**Before you pay, look at the stock of every row.** The page shows how many the shop has. 10
boards are to get parts, so it has to have that many times what the table says, and some to
spare: what is there today may be gone tomorrow.

**No substitute for U11 (`C529355`).** The program is made for exactly this part number. If
somebody offers another one, say no, even if it is called compatible.

Is one out of stock? Do not pick another one on this page: how a part lies, and which pin is
which, belongs to its number. Choose another one in the source and run `nihilo fab` again.

## 6. Compare the placement

The page draws its own pictures of the parts on the board. **This is the most important step: a
mistake can still be seen here.** Zoom in until one part fills the window. From afar, even a
socket that is turned by half looks right.

Every part must lie on its pads, and its pin 1 or cathode must be where the table says. There
our own printing has a round dot. The place of a part is shown when the pointer rests on it.

Look at these first. We know of nobody who has seen them in this preview at the angle in our
list:

| part | what it is | place in mm | angle | look for |
|---|---|---|---|---|
| D2 | SRV05-4-P-T7 | 8.00, 31.50 | 90 | pin 1 (IO1) at the upper right, at the dot |
| D4 | SRV05-4-P-T7 | 83.50, 32.25 | 0 | pin 1 (IO1) at the lower right, at the dot |
| D6 | SRV05-4-P-T7 | 8.00, 15.50 | 90 | pin 1 (IO1) at the upper right, at the dot |
| D8 | SRV05-4-P-T7 | 84.00, 16.50 | 270 | pin 1 (IO1) at the lower left, at the dot |
| D9 | 2A | 36.50, 27.75 | 180 | the cathode on the right, at the dot |
| D12 | SMBJ40CA | 39.50, 31.75 | 0 | it covers its pads; no dot is printed for it |
| D13 | SMBJ40CA | 29.25, 28.25 | 0 | it covers its pads; no dot is printed for it |
| D14 | SMBJ40CA | 21.50, 32.50 | 0 | it covers its pads; no dot is printed for it |
| D15 | SMBJ40CA | 47.00, 31.50 | 0 | it covers its pads; no dot is printed for it |
| D16 | SMBJ40CA | 13.50, 40.75 | 270 | it covers its pads; no dot is printed for it |
| D17 | SMBJ40CA | 36.50, 44.00 | 90 | it covers its pads; no dot is printed for it |
| J1 | WAFER-GH1.25-4PWB | 3.20, 32.00 | 90 | its opening looks to the left, over the edge |
| J2 | WAFER-GH1.25-4PWB | 88.80, 32.00 | 270 | its opening looks to the right, over the edge |
| J3 | WAFER-GH1.25-4PWB | 3.20, 16.00 | 90 | its opening looks to the left, over the edge |
| J4 | WAFER-GH1.25-4PWB | 88.80, 16.00 | 270 | its opening looks to the right, over the edge |
| J5 | XT30PW(2+2)-M.G.B | 23.00, 36.80 | 180 | its opening looks up, over the edge |
| J6 | XT30PW(2+2)-M.G.B | 46.00, 36.80 | 180 | its opening looks up, over the edge |
| SW1 | SK12D07VG4 | 75.00, 45.30 | 180 | its opening looks up, over the edge |
| SW2 | SK12D07VG4 | 63.00, 45.30 | 180 | its opening looks up, over the edge |
| U1 | ADS1256IDBR | 21.00, 11.00 | 270 | pin 1 (AVDD) at the upper left, at the dot |
| U2 | LMR16030PDDAR | 36.00, 23.00 | 270 | pin 1 (BOOT) at the upper left, at the dot |
| U3 | TJA1042T/3/1J | 59.00, 31.00 | 270 | pin 1 (TXD) at the upper left, at the dot |
| U8 | TPS26600PWPR | 21.00, 23.00 | 270 | pin 1 (IN) at the upper left, at the dot |
| U9 | LP5907MFX-2.5/NOPB | 12.00, 23.00 | 180 | pin 1 (IN) at the upper left, at the dot |
| U10 | TLV75533PDBVR | 52.75, 23.25 | 90 | pin 1 (IN) at the upper right, at the dot |
| U11 | STM32G431CBT6 | 51.00, 16.00 | 270 | pin 1 (VBAT) at the upper left, at the dot |
| U12 | TMP112AIDRLR | 80.00, 8.00 | 0 | pin 1 (SCL) at the upper left, at the dot; the dot at pin 1 |
| Y1 | 8MHz | 30.50, 9.50 | 270 | pin 1 (X1) at the upper left, at the dot; the marked corner lies on pad 1; half a turn does no harm |
| Y2 | 16MHz | 42.50, 17.25 | 270 | pin 1 (X1) at the upper left, at the dot; the marked corner lies on pad 1; half a turn does no harm |

Then at these. Parts that the factory draws alike were right in its preview:

| part | what it is | place in mm | angle | look for |
|---|---|---|---|---|
| Q1 | AO3400A | 15.50, 32.75 | 0 | pin 1 (G) at the lower right, at the dot |
| Q2 | AO3400A | 78.00, 29.50 | 270 | pin 1 (G) at the lower left, at the dot |
| Q3 | AO3400A | 11.75, 31.25 | 270 | pin 1 (G) at the lower left, at the dot |
| Q4 | AO3400A | 77.00, 25.50 | 180 | pin 1 (G) at the upper left, at the dot |
| Q5 | AO3400A | 66.25, 31.25 | 90 | pin 1 (G) at the upper right, at the dot |

These have been right in its preview before:

| part | what it is | place in mm | angle | look for |
|---|---|---|---|---|
| D1 | 1N4148W | 69.25, 36.75 | 270 | the cathode at the top, at the dot |
| D3 | 1N4148W | 76.75, 36.75 | 270 | the cathode at the top, at the dot |
| D5 | 1N4148W | 71.75, 36.75 | 270 | the cathode at the top, at the dot |
| D7 | 1N4148W | 74.25, 36.75 | 270 | the cathode at the top, at the dot |
| D10 | KT-0603R | 58.25, 13.00 | 270 | the cathode at the top, at the dot |
| D11 | KT-0603R | 60.50, 15.75 | 180 | the cathode on the right, at the dot |

These have no direction and only have to lie along their two pads: C1, C2, C3, C4, C5, C6, C7,
C8, C9, C10, C11, C12, C13, C14, C15, C16, C17, C18, C19, C20, C21, C22, C23, C24, C25, C26,
C27, C28, C29, C30, C31, C32, C33, C34, C35, C36, C37, C38, C39, C40, C41, C42, C43, C44, C45,
C46, C47, C48, C49, C50, C51, C52, C53, C54, C55, F1, L1, R1, R2, R3, R4, R5, R6, R7, R8, R9,
R10, R11, R12, R13, R14, R15, R16, R17, R18, R19, R20, R21, R22, R23, R24, R25, R26, R27, R28,
R29, R30, R31, R32, R33, R34, R35, R36, R37, R38, R39, R40, R41, R42, R43, R44, R45, R46, R47,
R48, R49, R50, R51, R52, R53, R54, R55, R56, R57, R58, R59, R60, R61.

**Something is wrong?** Do not pay.

- A part lies in the right place, but its pin 1 is elsewhere: the angle is wrong. It stands
  behind `cpl` in the package of the part. Add what is missing, counter-clockwise as you see it,
  run `nihilo fab` again and upload the new list.
- A part lies beside its pads: its place is wrong. That is the pair of millimetres behind `cpl`.
- All parts are off by the same: the page counts from another corner than the lower left one of
  the board. Show it to the support of the factory.

## 7. Compare the price

This is what the public price lists of the factory give for this order:

| position | USD | how it comes about |
|---|---|---|
| bare boards | 10.27 | 10 boards of 92 x 48 mm with 4 layers: 10.27, an estimate from the factory's price for 100 boards of 100 x 100 mm in 2024-03, for other numbers and sizes in proportion to boards with two layers |
| set-up and stencil | 9.71 | Economic service (parts on one side, all of them allowed there, on a board it takes), 8.18 + 1.53 |
| feeders | 46.05 | 15 of 48 part numbers are not Basic, 3.07 each: C98192, C13832, C19077590, C48467, C3029379, C167883, C28186, C90665, C132227, C544399, C165132, C404027, C529355, C28927, C2682775 |
| surface joints | 7.34 | 459 joints on 10 boards at 0.0016 |
| joints by hand | 6.53 | 18 joints on 10 boards at 0.0164, and 3.58 once: J5, J6, SW1, SW2 |
| placement check | 0.45 | option Confirm Parts Placement, once |
| parts | 168.85 | smallest orders included, piece by piece in `electronics/purchase.csv` |
| **together** | 249.21 | 24.92 for one of 10 devices |

Shipping, customs and taxes come on top. As a measure: 5 boards of 100 x 100 mm to the United
States by UPS were estimated at 26 USD, 100 of them at 55 USD. The factory also takes a few
pieces more of small parts, because machines lose some. Does the page ask for much more? See
which position it is before you go on. Often a field of the steps above is set differently.

## 8. Pay

Say what kind of product it is, save it to the cart, open the checkout, give address and way of
shipping, and pay. An order cannot be cancelled once the boards are being made.

## 9. Confirm the placement

Read your mail during the next days. The factory sends you the final placement and waits until
you confirm it; it may also have questions. Compare the placement with the tables above once
more: this time it is the one the machines work from.

## 10. When the boards arrive

- Count them. Sometimes fewer than the 10 come with parts on; the factory refunds what is
  missing.
- Compare the direction of the parts with the pictures in `report/`. The factory has tried
  nothing: the boards have never had power.
- Load the program from `firmware/` and test every board. How is not worked out yet: the boards
  can be ordered meanwhile, and `nihilo fab`, run to its end, puts the test into `test/` and
  tells here how it is used.

## What you have already

| part | what | how | pieces |
|---|---|---|---|
| U4, U5, U6, U7 | DAYSENSOR DYMH-103 20 kg button load cell, 1.5 mV/V, 350 ohm, dia 20 mm x 12 mm, DAYSENSOR DYMH-103-20kg | connected to the board | 40 |

That is for 10 devices, and in no price of this sheet: the source says `owned`. Count them
before you order.

## What nobody has verified

- The prices. They were read from public lists on 2026-12-23 and added up; the factory has not
  been asked about this board.
- How the page calls the fields for the layers inside, and what boards with more than two layers
  cost. Nobody has ordered one with this sheet yet, and the bill above is an estimate.
- The angles of D2, D4, D6, D8, D9, D12, D13, D14, D15, D16, D17, J1, J2, J3, J4, J5, J6, SW1,
  SW2, U1, U2, U3, U8, U9, U10, U11, U12, Y1, Y2. They come from comparing drawings, not from
  the factory's preview.
- That the factory counts places from the lower left corner of the board. None of its pages says
  so; its own tools do. You see it as soon as parts lie on their pads.
- Whether all parts are still in stock at these prices. The oldest was looked up on 2026-12-23.
- That the finished board works. It was calculated and simulated; the first one in your hands is
  the first proof.
