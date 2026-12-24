# Boards from the shelf: what their makers write, and what to measure on them (long version)

State: 2026-12-24, about an hour of reading. Nothing was bought, plugged in or measured by me. A board section says what the
documents named at its head say, in my words. Marks: **[S]** a page of somebody else (shop, reseller) · **[C]** my own
conclusion or arithmetic · **[?]** no document found, or one that may not be fetched by a program. Pin names are those of
the chip. "High = lit" speaks of the level at the chip's pin. Pins are written "connector-pin": CN10-30.

## 0. Decisions

1. **NUCLEO-G431RB first.** Probe, serial port and crystal are on it, the chip's own current runs over a jumper, nothing has
   to be soldered; and its timers (5.9 ns) can time the edges of the other two boards, which are 3.3 V as well [C].
2. **It is not a drop-in for the cheap core board**: 24 MHz against 8 MHz crystal, lamp on PA5 against PC6, reference 3.25 V
   against the supply, no probe and no serial chip on the cheap one. Two packages in `registry/board`.
3. **The USB socket of the ESP32-C3-DevKitM-1 does not reach the C3's own USB**, it ends at a CP2102N on UART0. Loading goes
   through the ROM's serial loader there, over the native USB only on compact boards. The order code is end of life too.
4. **"SuperMini" is a shape that many copy, not a product.** Take a compact C3 whose maker publishes a schematic (section 4).
5. **On WCH's evaluation board lamps, serial line and user button are not wired to the chip**: a wiring list belongs to it.
6. **Servo: the 12 V version** (STS3215-C018, sold by Waveshare as "ST3215") with a supply and an adapter for 12 V.
7. **Two comparisons need no purchase**: others have published what a real STS3215 and a real CH32V003 did (section 7, below the table).

| Board | lamp | button | line to the computer | crystal | taken or shared pins | loaded by |
|---|---|---|---|---|---|---|
| NUCLEO-G431RB | PA5, high = lit | PC13, high | PA2, PA3 through the ST-LINK | 24 MHz | PA2, PA3, PA13, PA14; PB3 (SWO), PA15 (JTDI) lead to the probe; PC14, PC15, PF0, PF1 | ST-LINK on the board |
| WeAct STM32G431CBU6 | PC6, high = lit | PC13, high, needs the inner pull-down | own USB, or adapter at PA9, PA10 | 8 MHz | PA11, PA12, PA13, PA14, PF0, PF1; PB8 has 10 kΩ to ground | SWD probe, or USB with BOOT0 |
| ESP32-C3-DevKitM-1 | RGB at IO8 | IO9, low | IO21, IO20 through a CP2102N | 40 MHz | IO8, IO9, IO2 at start; IO20, IO21 | serial, without a button |
| Waveshare ESP32-C3-Zero | RGB at IO10 | IO9, low | own USB, IO18, IO19 | 40 MHz [C] | IO18, IO19; IO8, IO9, IO2 at start | own USB; hold BOOT while plugging in, says the maker, every time |
| WeAct ESP32-C3 | IO8, low = lit | IO9, low | own USB, IO18, IO19 | 40 MHz | as above | own USB; K1 for the ROM's loader |
| CH32V003F4P6-EVT-R0 | two at P4, low = lit, not wired | only reset | none: PD5, PD6 to the LinkE | 24 MHz | PA1, PA2 dead; PD1 (SDI), PD7 (reset) | WCH-LinkE only |

## 1. NUCLEO-G431RB (ST)

UM2505 Rev 7, 21 May 2026: https://www.st.com/resource/en/user_manual/um2505-stm32g4-nucleo64-boards-mb1367-stmicroelectronics.pdf ·
schematic MB1367-G431RB-C04, sheets of 21 Jan 2019 (3 to 6 read, not the one of the ST-LINK):
https://www.st.com/resource/en/schematic_pack/mb1367-g431rb-c04_schematic.pdf · chip: DS12589 Rev 6 (October 2021) and RM0440
Rev 7 (February 2022), the copies in WeAct's repository (section 2); newer revisions exist.

- **Chip** STM32G431RBT6, LQFP-64, 128 KB flash, 32 KB RAM. Board C04 in all versions sold (`NUG431RB$AT1` to `$AT4`).
- **Clocks** HSE 24 MHz, 20 ppm (X3, SB25+SB26 closed; 8 MHz from the ST-LINK over SB27 instead, open). LSE 32.768 kHz,
  20 ppm (X2, SB30+SB31 closed). So PF0, PF1, PC14, PC15 are on no header (SB28, SB24, SB32, SB29 open).
- **Supply** Micro-USB CN1 → switch, which closes after the computer has granted 500 mA → JP5 [1-2] → 5V → LD39050PU33R → SB5
  → 3V3 → **JP6, the jumper for the chip's current** → VDD. Above 300 mA, or without a computer: VIN 7-12 V (JP5 [3-4]), E5V
  (JP5 [5-6]), a USB charger (JP5 [7-8]). 3.0-3.6 V into the pin 3V3 works too, the ST-LINK is dead then.
- **VREF+ is 3.25 V, not VDD**: JP8 [1-2] takes it from a TL1431 with a buffer. JP8 [2-3] connects it to VDD.
- **Lamp** LD2 green: PA5 → 47 kΩ → transistor → LED with 510 Ω at 3V3; high = lit; its current does not run over JP6. PA5 is
  D13 too. LD1, LD3 and LD4 belong to the ST-LINK and the supply.
- **Buttons** B1 blue → PC13: pressed = high, 100 kΩ to ground, 100 nF. B2 black → NRST to ground, 100 nF.
- **Serial line to the computer** PA2 = TX, PA3 = RX (LPUART1 or USART2) over SB17+SB23 to the ST-LINK. **PA2 and PA3 are on no
  header as delivered**; D1/D0 carry PC4/PC5 (USART1) over SB13+SB19.
- **Programming** STLINK-V3E over the same USB: SWD on PA13/PA14, serial port, or the file dropped on its disk. SWO on PB3 (SB15).
  Boot loader: BOOT0 is PB8, 10 kΩ to ground behind JP7, which is not fitted; as a pin it counts only if the option bytes say so.
- **Bridges closed** 1-7, 9, 11, 13, 15, 16, 17, 19, 23, 25, 26, 30, 31, 33, 35, 36, 38-41; **open** 8, 10, 12, 14, 18, 20, 21, 22,
  24, 27, 28, 29, 32, 34, 37. SB14 closed and R34 off would make VREF+ 2.5 V.

| Header | pins with the chip's pin |
|---|---|
| CN8 | 1 A0 PA0 · 2 A1 PA1 · 3 A2 PA4 · 4 A3 PB0 · 5 A4 PC1 · 6 A5 PC0 |
| CN5 | 1 D8 PA9 · 2 D9 PC7 · 3 D10 PB6 · 4 D11 PA7 · 5 D12 PA6 · 6 D13 PA5 · 7 GND · 8 VREF+ · 9 D14 PB9 · 10 D15 PB8 |
| CN9 | 1 D0 PC5 · 2 D1 PC4 · 3 D2 PA10 · 4 D3 PB3 · 5 D4 PB5 · 6 D5 PB4 · 7 D6 PB10 · 8 D7 PA8 |
| CN6 | 1 - · 2 IOREF · 3 NRST · 4 3V3 · 5 5V · 6, 7 GND · 8 VIN |
| CN7 odd | 1 PC10 · 3 PC12 · 5 VDD · 7 PB8 · 13 PA13 · 15 PA14 · 17 PA15 · 19 GND · 21 PB7 · 23 PC13 · 33 VBAT · 35 PC2 · 37 PC3; 9, 11 free, 25-31 the crystals' pins, open |
| CN7 even | 2 PC11 · 4 PD2 · 6 E5V · 8, 20, 22 GND · 12 IOREF · 14 NRST · 16 3V3 · 18 5V · 24 VIN · 28 PA0 · 30 PA1 · 32 PA4 · 34 PB0 · 36 PC1 · 38 PC0; 10, 26 free |
| CN10 odd | 1 PC9 · 3 PB8 · 5 PB9 · 7 VREF+ · 9 GND · 11 PA5 · 13 PA6 · 15 PA7 · 17 PB6 · 19 PC7 · 21 PA9 · 23 PA8 · 25 PB10 · 27 PB4 · 29 PB5 · 31 PB3 · 33 PA10 · 35 PC4 · 37 PC5 |
| CN10 even | 2 PC8 · 4 PC6 · 6 PC5 · 8 5V of a charger · 12 PA12 · 14 PA11 · 16 PB12 · 18 PB11 · 20 GND · 22 PB2 · 24 PB1 · 26 PB15 · 28 PB14 · 30 PB13 · 32 AGND · 34 PC4; 10, 36, 38 free |

- **At power-up** (RM 9.3.1) most pins are analog, without a pull; PA13, PA15, PB4 have a pull-up and PA14 a pull-down for the probe; PB3 is
  JTDO, floating; PB8 is an input until the option bytes are read. The probe drives PA3, the end of the serial line.
- **Only 3.3 V** (type TT, 4.0 V absolute): PA0-PA7, PB0-PB2, PB10, PB13, PB14, PC1, PC5, that is A0-A4, D0, D6, D11-D13. The
  others stand 5 V, while the chip is powered and with their pull resistors off (DS tables 12 and 14).
- **Traps** Until firmware sets `UCPD1_DBDIS`, a high level at PA9 (D8) switches 5.1 kΩ to ground onto PB6 (D10), and one at
  PA10 (D2) onto PB4 (D5) (DS table 12, note 6); Nihilo's start-up code sets it. PC13-PC15 may only sink 3 mA. With VIN or E5V:
  supply first, USB after. For a complete current reading JP8 has to be at [2-3].

## 2. WeAct Studio STM32G431CBU6 core board (the cheap one with the same chip)

https://github.com/WeActStudio/WeActStudio.STM32G431CoreBoard (commit 005af63, 3 Nov 2026), schematic V1.0 of 4 May 2023 (or 5 April;
the sheet says 4/05/2023) in `Hardware/QFN48`. A longer board and one with the LQFP-48 are in there too.

- **Chip** STM32G431CBU6, QFN-48, 128/32 KB. **Clocks** HSE **8 MHz** ±10 ppm, LSE 32.768 kHz; PC14, PC15 reach the header over SB1, SB2.
- **Supply** USB-C → diode D4 (SB10 bridges it) → VCC → ME6216A33 or ME6239A33 → 3.3 V. The sheet allows 3.3-20 V at VCC, but which
  regulator a board has is not said [?]. VREF+ = VDDA through 0 Ω. VBAT over two diodes from 3.3 V or the pin VB.
- **Lamp** blue: PC6 → 5.1 kΩ → LED → ground, high = lit. A red one shows the supply. **Buttons** user key PC13 → 330 Ω → 3.3 V,
  pressed = high, **no resistor to ground on the board**: switch the inner one on. Reset key, 100 nF. BOOT0 key: PB8 to 3.3 V, 10 kΩ to ground.
- **Computer** USB data go straight to PA11/PA12; there is **no serial chip**: use the chip's USB or an adapter at PA9/PA10. 5.1 kΩ at
  CC over SB8, SB9. For USB Power Delivery there are SB3 PA9-PB6, SB5 PA10-PB4, SB6 PB6-CC1, SB7 PB4-CC2 and SB4, VBUS over 100 kΩ and 10 kΩ to
  PB2. The sheet does not say which are closed; Zephyr's page of the board has SB8, SB9 closed and SB3 to SB7 open as delivered [S]:
  https://docs.zephyrproject.org/latest/boards/weact/stm32g431_core/doc/index.html
- **Programming** 4 pins P3: 1 3.3 V, 2 SWDIO (PA13), 3 SWCLK (PA14), 4 GND, with any SWD probe; or the ROM loader over USB: hold
  BOOT0, press and release reset, release BOOT0 half a second later. Zephyr warns that this may fail on a cable from C to C [S].
- **P1** 1, 2 VCC · 3, 4 GND · 5 PB12 · 6 PB13 · 7 PB14 · 8 PB15 · 9 PC6 · 10 PA8 · 11 PA9 · 12 PA10 · 13 PA11 · 14 PA12 · 15 PA15 · 16 PC10 ·
  17 PC11 · 18 PB3 · 19 PB4 · 20 PB5 · 21 PB6 · 22 PB7 · 23 PB8 · 24 PB9.
- **P2** 1, 2 3.3 V · 3, 4 GND · 5 PB10 · 6 PB11 · 7 PB2 · 8 VREF+ · 9 PB0 · 10 PB1 · 11 PA7 · 12 PC4 · 13 PA5 · 14 PA6 · 15 PA3 · 16 PA4 ·
  17 PA1 · 18 PA2 · 19 NRST · 20 PA0 · 21 PC14 · 22 PC15 · 23 VB · 24 PC13.
- **Copies** The maker names their signs: no "WeAct" with a version on the back, headers and board in one bag, "V3V" printed for "3V3".
- Power-up state, 5 V tolerance and the pull-downs of PB4 and PB6 are those of the chip, section 1.

## 3. ESP32-C3-DevKitM-1 (Espressif)

User guide: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c3/esp32-c3-devkitm-1/user_guide.html (no revision, read
2026-12-24) · schematic V1.0, 20 May 2021: https://dl.espressif.com/dl/schematics/SCH_ESP32-C3-DEVKITM-1_V1_20200915A.pdf · chip:
datasheet v2.5, https://www.espressif.com/sites/default/files/documentation/esp32-c3_datasheet_en.pdf ; technical reference manual, pre-release
v0.6, the copy in WeAct's repository (section 4)

- **Order code** the guide marks `ESP32-C3-DevKitM-1` as end of life; the current one is `ESP32-C3-DevKitM-1-N4X`.
- **Chip** module ESP32-C3-MINI-1: 4 MB flash and the 40 MHz crystal inside.
- **Supply** Micro-USB → 1N5819 → 5V → SGM2212-3.3 → 3V3. USB, the 5V pins and the 3V3 pins exclude each other. Red lamp at 5 V.
- **Computer** the socket leads only to a CP2102N at UART0: IO21 = TX, IO20 = RX, up to 3 Mbit/s. **The resistors R2, R3 to IO18/IO19 are
  not fitted.** For the C3's own USB cut a cable open: J3-13 = IO18 = D−, J3-14 = IO19 = D+.
- **Programming** DTR and RTS of the CP2102N pull EN and IO9 through two transistors, so no button is needed. By hand: hold BOOT (IO9
  to ground), press RST. EN has 10 kΩ and 1 µF.
- **Lamp** one addressable RGB LED (SK68XX) at **IO8**, which has 10 kΩ to 3V3 and is a strapping pin. No plain LED.
- **J1** 1 GND · 2, 3 3V3 · 4 IO2 · 5 IO3 · 6 GND · 7 RST · 8 GND · 9 IO0 · 10 IO1 · 11 IO10 · 12 GND · 13, 14 5V · 15 GND.
- **J3** 1 GND · 2 IO21 · 3 IO20 · 4 GND · 5 IO9 · 6 IO8 · 7 GND · 8 IO7 · 9 IO6 · 10 IO5 · 11 IO4 · 12 GND · 13 IO18 · 14 IO19 · 15 GND.
- **Start** IO9 high runs the flash; IO9 low with IO8 high waits for a download. Hold them for 3 ms after EN has risen. IO2 decides
  nothing, but Espressif advises a pull-up. IO8 and IO2 float by themselves, IO9 has a weak pull-up inside.
- **At power-up** (datasheet tables 2-1, 2-2) no pin has a pull, except up at IO6, IO9, IO20 and IO19 (that of USB). **IO21 drives high
  and sends the ROM's greeting, IO18 drives high for some 50 µs**, IO6, IO7, IO10 and IO20 low for 5 ns.
- **Levels** at most VDD + 0.3 V: **no pin stands 5 V.** Weak pulls 45 kΩ typical. ADC 12 dB: 0-2.5 V, ±35 mV after calibration (table 5-6).

## 4. Compact ESP32-C3 boards: two with a schematic, and the "SuperMini"

**Waveshare ESP32-C3-Zero**: https://docs.waveshare.com/ESP32-C3-Zero , schematic of 19 Oct 2023, no revision:
https://files.waveshare.com/wiki/ESP32-C3-Zero/ESP32-C3-Zero-Sch.pdf . With pins soldered on it is called ESP32-C3-Zero-M.

- ESP32-C3FH4 (4 MB inside), crystal without a value on the sheet. USB-C, 5.1 kΩ at CC, data straight to IO18/IO19 = the C3's own USB.
- The socket's 5 V **is** the pin 5V, no diode: never feed both. ME6217C33 → 3.3 V, 800 mA by the maker's word. External 3.7-6 V at 5V.
- Lamp: WS2812 at IO10, fed from 5 V. No plain LED, no power lamp, no serial chip: the best of these for measuring current [C].
- BOOT = IO9 to ground, RESET = EN with 10 kΩ, 100 nF. **No pull-ups drawn at IO2, IO8, IO9.** To load: hold BOOT while plugging in.
- 18 pads in the order of the sheet: IO21, IO20, IO19, IO18, IO10, IO9, IO8, IO7, IO6, IO5, IO4, IO3, IO2, IO1, IO0, 3.3 V, GND, 5V.

**WeAct ESP32-C3 core board**, V1.0 of 23 Oct 2022: https://github.com/WeActStudio/WeActStudio.ESP32C3CoreBoard (`Hardware`)

- 40 MHz ±10 ppm. USB-C (own USB) → B5819W (SB1 bridges it) → VDD5V → ME6211A33 → 3.3 V; a second diode from the pin VBAT.
- Lamp blue: 3.3 V → 5.1 kΩ → LED → IO8, **low = lit**. IO8, IO9, IO2 with 10 kΩ to 3.3 V, EN 10 kΩ and 100 nF. K1 IO9 over 330 Ω, K2 reset.
- P1: 1-8 IO0-IO7 · 9 VDD5V · 10 VBAT · 11, 12 GND. P2: 1 IO21 · 2 IO20 · 3 IO19 · 4 IO18 · 5 IO10 · 6 IO9 · 7 IO8 · 8 EN · 9, 10 3.3 V · 11, 12 GND.

**SuperMini**, as NologoTech describes it: https://www.nologo.tech/product/esp32/esp32c3/esp32c3supermini/esp32C3SuperMini.html

- ESP32-C3FN4, 40 MHz, USB-C → BAT60J → ME6211 → 3.3 V, own USB over 22 Ω; blue LED 3.3 V → 5.1 kΩ → IO8, low = lit; 10 kΩ at IO2, IO8, IO9.
- H1 1-6 IO5-IO10, 7 IO20, 8 IO21; H2 1-5 IO0-IO4, 6 3.3 V, 7 GND, 8 5V (before the diode). IO18, IO19 on no header.
- **Undocumented**: revision and date of the schematic (a picture without title block), tolerance of the crystal, highest current, antenna.
  The page's two examples disagree about the lamp's polarity, and it claims a floating-point unit, which an rv32imc core has not.
  Whether a board of the same shape from another seller is the same circuit, nobody says.

## 5. CH32V003F4P6-EVT-R0 and WCH-LinkE (WCH)

https://github.com/openwch/ch32v003 (WCH's own, commit 4e1b743, 19 Oct 2026): schematic `SCHPCB/CH32V003F4P6-R0-1v1` of 31 Jan 2023, board manual
`EVT/PUB/CH32V00x Evaluation Board Reference-EN.pdf` V1.3, `WCH-LinkUtility/Doc/WCH-LinkUserManual-EN.pdf` V1.8.

- **Chip** CH32V003F4P6, TSSOP-20. **Clock** crystal 24 MHz on PA1/PA2. **Both pins of the header P1-7, P1-8 are dead** (R4, R5 not
  fitted); to use them fit R4, R5 and take off Y1, C7, C8.
- **Supply** USB-C, for power only → switch S2 → fuse 500 mA → LDO 6219P33 → 3.3 V. For 5 V bridge R10. **The CC resistors R11, R12 are not
  fitted**: a cable from C to C should give nothing, take one from A to C [C]. The power lamp (1 kΩ) hangs on the chip's own supply.
- **Lamps** LED1, LED2 with 1 kΩ from 3.3 V, low = lit, **connected to nothing but the header P4**: two wires. **Button** S1 = reset (PD7,
  100 nF), which works only while the option bytes give PD7 to the reset (RST_MODE other than 11b). No other button.
- **No serial line to the computer**: PD5 (TX), PD6 (RX) to RX, TX of the WCH-LinkE with two wires.
- **Programming** one wire, SDI at PD1 (P2-6), and only with a **WCH-LinkE** (its manual, table 5, names the WCH-LinkW too); **WCH-Link and WCH-DAPLink
  cannot**. The boot loader (PD5/PD6) runs only if a program jumps there.
- **P1** 1, 2 VCC · 3 PD4 · 4 PD5 · 5 PD6 · 6 PD7 · 7 PA1 · 8 PA2 · 9 PD0 · 10 PC0 · 11-14 GND.
- **P2** 1, 2 VCC · 3, 4 GND · 5 PD3 · 6 PD1 · 7 PD2 · 8 PC7 · 9 PC6 · 10 PC5 · 11 PC4 · 12 PC3 · 13 PC2 · 14 PC1.
- Pins at power-up and 5 V tolerance: in WCH's datasheet, which programs may not fetch from its site [?].
- **WCH-LinkE** serial port 1200 to 921600 baud (**not 1 Mbit/s, the servo's speed**); gives 3.3 V or 5 V; wires up to 30 cm. Two modes: RISC-V
  (blue lamp off at rest) and ARM (on), changed by holding ModeS while plugging in; in the latter it is a CMSIS-DAP probe with SWD, so it
  serves the board of section 2 too.

## 6. Feetech STS3215 and its adapters

Maker's specification of the 7.4 V version (C001), A/0 of 10 April 2020, machine translation kept by a dealer:
https://core-electronics.com.au/attachments/uploads/sts3215-smart-servo-datasheet-translated.pdf ; of C046 (15 April 2025):
https://akizukidenshi.com/goodsaffix/ST-3215-C046%20SEPC.pdf . For the 12 V version only Waveshare's table [S]: https://docs.waveshare.com/ST3215_Servo

| | C001 | C018 [S] | C044 / C046 |
|---|---|---|---|
| Supply; gears | 4-7.4 V; 1:345 | 6-12.6 V; 1:345 | 5-8.4 V; 1:191 / 1:147 |
| Stall torque, current | 19.5 kg·cm, 2.5 A at 7.4 V | 30 kg·cm, 2.7 A at 12 V | 16 / 14.4 kg·cm, 3.8 / 3.3 A |
| No load: speed, current | 52 rpm, 150 mA | 45 rpm, 200 mA (another shop: 180) | 86 / 106 rpm, 420 / 500 mA |
| Rated torque, current; at rest | 5 kg·cm, 650 mA; 6 mA | 10 kg·cm, 900 mA; [?] | 5.2 / 4.8 kg·cm, 1.2 / 1.1 A; 21 mA |

- **Connector** 5264, 3 pins: 1 GND, 2 supply, 3 data; two sockets on each servo for a chain. 0.088° per step, backlash up to 0.5°.
- **Wire** half duplex, TTL, 8N1, 38400 to 1 Mbit/s, 1 Mbit/s as delivered. IDs 0-253, every new servo has ID 1: connect one at a time first.
- **Registers** and their initial values, as Waveshare prints them [S]: https://docs.waveshare.com/Memory_Map_Explanation/ST_Servo_Memory_Map_Explanation
- **Protections** (C001, C044, C046) blocked at over 80 % for 2 s; **over 2 A for 2 s**; over 70 °C; supply out of range. All can be set. The table of
  registers has 511 × 6.5 mA = 3.3 A as the initial value of the current instead (register 28), and calls register 7, the delay of the answer, reserved.
- **Waveshare Bus Servo Adapter (A)**, schematic of 12 Aug 2024 without revision:
  https://files.waveshare.com/wiki/Bus-Servo-Adapter-(A)/Bus%20Servo%20Adapter%20(A)-Sch.pdf . Supply 9-12.6 V (5-8.4 V too) by a DC plug 5.5 × 2.1,
  **not protected against reversal**, or by a terminal, which is; it reaches the servos unregulated, so it must be the servo's own voltage. USB-C (CH343P)
  feeds the logic alone. Jumper **A** = the UART pins, **B** = USB.
- **Its half duplex** needs no direction signal: a low TX enables a driver (74LVC1G126) that pulls the wire low; a high TX lets go and 10 kΩ raise the
  wire to 3.3 V. The receiver (74LVC1G125) is off while the driver is on: **no echo of the own bytes**, and slow rising edges.
- **FE-URT-1** (Feetech, manual of 2018/2020, copy: https://mantech.co.za/datasheets/products/fe-urt-1%20specs.pdf): Mini-USB, CH340C, 50 bit/s to 1 Mbit/s,
  servo supply at a 5.08 mm terminal (6 A at the most; do not swap the poles), 3 pins for TTL and 4 pins for RS-485 servos, 5 or 3.3 V levels, direction by
  hardware. No schematic: whether it echoes is not said [?].

## 7. What can be compared

Ordered by how much a wrong number hurts a robot joint or a battery sensor. "Alone" = by the firmware itself, no instrument, no wire. The numbers of
Nihilo are those of the branches esp32, stm32-comms, stm32-motor and cortex of today.

| # | What, and whom it hurts | Nihilo today | How to measure | Expect |
|---|---|---|---|---|
| 1 | **Time of a control step from flash**, G431 at 170 MHz. Too long: the current loop misses its period | Arm's table, a division always 12 cycles, refilling after a jump always 2; no waits while ICEN is on, "what a miss costs is not counted" (`soc/clock.c`) | alone: DWT cycle counter around straight code, loops, tables, calls and a real step; caches on, off, just emptied; the same from CCM RAM | exact to 1 cycle. 4 wait states at 170 MHz, paid at least once per miss; the cache holds 1 KB of code, 256 B of data (RM 5.3) |
| 2 | **Converter of the G431: offset, gain, scatter.** Torque ripple, wrong torque limit | ideal once calibrated, which STATUS does not say; the factor and the error without it are assumed (`soc/adc.c`) | alone: 4096 readings of VREFINT; two resistors 3V3-A0-GND; meter at CN5-8 for the true VREF+ | datasheet: total error 5.9 typ, 6.9 max steps, 10.4 bits effective (table 62). Factory value of VREFINT good to 0.3 % [C] |
| 3 | **Into and out of an interrupt**, G431. Currents sampled at the wrong moment | 12 cycles, 17 more for floating point, 6 from one to the next, 8 back (estimate); waits for vector and frame not added (`rt/nh_cortex.c`). A user of a G491 at 160 MHz found 26 to 72 cycles for a round of two handlers that call each other, by where code and stack lie [S]: https://community.st.com/stm32-mcus-products-25/interrupt-curiosity-stm32g491-154481 | alone: TIM1's update asks, the handler reads TIM1's counter first; behind loads of several kinds | exact to 1 cycle, 5.9 ns; the scatter counts more than the mean |
| 4 | **Servo: answer, lag, speed, friction.** An arm that swings | motor fitted by others (BAM), answer after 500 µs, 1 ms steps, no backlash, no lag from goal to torque; 1.7 to 4.5° off the recordings of a real one, below | adapter: step and sine, position read back as fast as the wire allows, time from the last byte of the goal to the first motion; duty raised until it moves; weight on a lever, kitchen scale | position 0.09°, time 10 µs at the wire, 1 ms over USB, torque 5 % [C] |
| 5 | **CH32V003: cycles per instruction, interrupt.** Awake time is charge; lamps and I2C are timed on it | assumed, STATUS says so (`rt/nh_cpu.h`): 1, access 2, jump 3, one more at 48 MHz for a jump or 4 bytes; entry 14, or 16, after others (`soc/core.c:27`) | begun, see below; alone: SysTick at HCLK around the loops of 1, from flash and RAM, at 24 and 48 MHz | exact to 1 cycle |
| 6 | **Sleep current, waking.** Battery life | typical values: CH32V003 awake after 30 or 200 µs; Stop and Standby of the G4 and all sleep of the C3 refused | meter with a µA range, and a chip alone on its supply (section 5: the lamp has to go); time: pin edge into the Nucleo | meter 1 % and its own voltage drop; 1 µs |
| 7 | **Clocks.** Period of waking, serial errors | HSI16 ±1 %, LSI 29.5-34 kHz; CH32V003 ±2.2 %, 100-150 kHz; C3 slow clock 95-177 kHz, an estimate | alone: TIM16 captures HSE/32 or LSI inside the G4; the C3's timer group counts its slow clock in crystal cycles; CH32V003: the same LSI interval once from HSI, once from the crystal | 20 ppm; one chip is one sample, not the spread |
| 8 | **Servo: current, protection.** Sagging supply, or a joint that lets go | at rest 30 mA (12 V), 6 mA (7.4 V); stall 2.9 A; limit 3.25 A, never reached (section 8) | meter in the supply; registers 28, 38, 69 as delivered | 1 to 2 %; 6.5 mA per step |
| 9 | **PWM: dead time, trip.** A burnt half bridge | steps of 5.9 ns; the way from pin to output of a break is left out | wires D7 (PA8, CH1) - A0 and D11 (PA7, CH1N) - A1, both captured by TIM2; trip: D4 as output - D12 (PA6, BKIN) | 1 tick, 5.9 ns |
| 10 | **C3: flash cache, interrupt.** Lost bytes at 1 Mbit/s | filling the cache costs nothing; entry 8 cycles, half of it an estimate | alone: counter CSRs 0x7E0-0x7E2, first pass against second | exact to 1 cycle; cache 16 KB, 8 ways, 32 bytes a line (TRM 3.3.3.2) |
| 11 | **Supply up to the first instruction.** Undriven gates and brakes | G4 250 µs, after a reset 10 µs (estimate); CH32V003 13.5 ms, after a reset 0.3 ms, factory loader not counted; C3 3 ms + greeting + 5 ms (estimates) | the Nucleo pulls EN or NRST low through a wire and captures the first edge of a pin; or an analyser | 1 µs; from the supply on some 50 µs [C] |
| 12 | **Converters of C3 and CH32V003.** Battery empty too early, or drained | C3: curve and fuses after ESP-IDF, ±35 mV; CH32V003 ideal once calibrated, 100 clocks and 12 steps assumed, reference 1.17-1.23 V | two resistors at 3V3 and a meter | meter 0.5 % |
| 13 | **Edges and gaps of I2C, SPI, serial; echo** | software I2C 271-289 kHz (CH32V003), 345 kHz (C3); the G4's serial ports and SPI pass whole words, no edges; the CH32V003 hears its own bytes in half duplex, assumed | analyser, or the Nucleo's capture; echo: alone, PD5 with a pull-up | 42 ns with 24 MHz; no rise times |
| 14 | **Current awake** | G4 (0.24 mA + 0.139 mA/MHz) × 1.07 = 25.5 mA at 170 MHz; C3 22 mA at 80 MHz | JP6, JP8 at [2-3], meter; the C3 only with its board | datasheet: 24.0 mA with CoreMark from RAM; 2 % |
| 15 | **Regulator near its limit, strength of outputs** | typical values; outputs 50, 40, 33 Ω, partly estimates | meter; 330 Ω at a pin, read by the converter | 5 % |

**Row 4 can begin today, without a purchase.** BAM publishes what a real 7.4 V servo did: 100 recordings of 6 s, goal and angle some 330 times a second, 0 to 1.084 kg at 0.10 and
0.15 m (up to 1.6 Nm), P = 4, 8, 16, 32: https://huggingface.co/buckets/Gregwar/bam_data (`feetech_sts3215_raw.zip`, 5 MB, no licence beside it: read it, do not commit it). One of a 12 V servo is
linked in BAM's `docs/usage/actuators.rst`; not fetched. The present test, `crates/nihilo-native/tests/servo/bam_referee.py`, compares with BAM's simulation only, and with its friction
model M1 for both voltages. I drove `sts.h` and `motor.h`, unchanged, with the numbers of the C001 package through all 100 recordings [C]; mean distance between the angles:

| 7.4 V, protections off | no limit of acceleration | register 85 at 254, as in the package | at 50, the factory's |
|---|---|---|---|
| package, `loss` 41.5 % | **1.70°** (nothing on the shaft 0.44°) | 4.54° (3.45°) | 10.7° |
| `loss` 30 % | 1.08° | 3.82° | 10.1° |
| BAM's M5, the fit from which the package has its motor | 0.97° with its lag, 1.03° without | - | - |

So that servo ran without a limit of acceleration (the recordings do not say it, the unloaded runs show it), and under the loads of an arm the package loses too much in the gears:
the stall torque of the datasheet and the recordings want two numbers, not one. The lag matters little here, 0.04 to 0.06°.
**Row 5 has begun too.** Somebody timed a CH32V003 at 48 MHz with an analyser: https://github.com/CaiB/CH32V003-Architecture-Exploration (Apache-2.0, commit e293b2a, `Analysis/`) [S]. 2-byte
instructions take 1 cycle each, as assumed; 5 of 4 bytes in a row take 8 and 9 take 16, where Nihilo counts 10 and 18 [C]. Loads, stores and jumps were not timed.

**What stops `examples/truth` from printing the same lines in the simulation today.** The models refuse: inner inputs of a timer (`TIMx_TISEL`), MCO,
the converters to analog, Stop and Standby of the G4; events other than cycles in the C3's counter, its timer groups, its sleep, code in RAM; the crystal of the CH32V003.
HSI16 and LSE of the G4 can be compared without inner inputs: a serial port that runs from them sends 1000 characters, the cycle counter, which runs from the crystal, says how long
that takes; alone, and modelled today [C]. What stays refused is printed as "not simulated", not left out.

**Rules for the record.** One line per number with unit, chip, package, clock, temperature sensor, serial number left out; every number measured 100 times, smallest,
median, largest. Interrupts off for 1, 5 and 10. The first pass and the second are two numbers. Compare spreads, not single values.

## 8. Where a document and Nihilo disagree

1. `plan/later.md` section 8 loads the C3 of the DevKitM-1 over its USB, and wants lamp, button and serial line on each board: see 0.3, 0.5.
2. `registry/servo/sts3215/sts.h:186` protects at 500 × 6.5 mA = 3.25 A. The maker's specifications say 2 A for 2 s, the published table of registers says 511 and calls 500 the
   highest that can be set. At 3.25 A it never acts, for a blocked motor draws 2.5 to 2.9 A; at 2 A it does. The first question to a real servo: what stands in register 28.
3. `registry/mcu/stm32/soc/power.c`: "nor has DS" about the wait for VOSF. DS12589 Rev 6, table 36, has it: 20 µs typical, 40 µs at the most.
4. `hal_supply_mv()` of the STM32G4 works out VREF+, which on a Nucleo as delivered is 3.25 V and not the supply (1.5 % less).
5. `registry/servo/sts3215/package.nhl` lets C018 have 4-14 V; Waveshare says 6-12.6 V, another shop 4-14 V. Decide on the maker's own specification.
6. The start of the servo: `sts.h:175` puts 254 into register 85 as "not published: the largest, so that it limits nothing". BAM's documentation (`docs/usage/actuators.rst`, commit a3d02da,
   10 Dec 2026) gives the factory's values, 0 in 41, 50 in 85, 1 in 86, measured on firmware 3.10 at 12 V: 7.7 rad/s². And 254 does limit, to 39 rad/s²: section 7.
7. The friction of the servo: `package.nhl:7` says that BAM's fits know nothing of losses under a high load. Its models M3 to M6 have friction that grows with the load, and m5, from which
   C001 takes its motor, has 0.24 of the outer torque and 0.15 more near standstill. The package leaves these out and puts `loss` in their place; STATUS names only the latter.
8. The lag of the servo: the package does not take over BAM's `command_delay`, 4.1 ms in the fit for 12 V and 5.2 ms in the one for 7.4 V, and STATUS does not say so. BAM calls it the way over
   the bus plus the servo's own control period, a property of its rig; how much of it is in the servo, nobody has said. 4.1 ms are 7 to 15 degrees of phase at 5 to 10 Hz [C].
9. STATUS does not say that the converters of the STM32G4 and the CH32V003 are ideal once calibrated: no scatter, offset, gain or linearity error (row 2).
10. Reset of the CH32V003: the package calls it a "reset input as shipped"; WCH's board manual makes the button depend on RST_MODE. Both can be true. Read the option bytes first.

## 9. Not verified

Everything about the CH32V003 that only its datasheet and manual say; a specification of the C018 by its maker; the ST-LINK's sheet; the bridges and the regulator of the WeAct boards as delivered;
the crystal of the ESP32-C3-Zero; how well a cheap analyser keeps its 24 MHz; whether today's stock is of the revision read here.
