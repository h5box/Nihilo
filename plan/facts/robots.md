# Robots: what they consist of, and what Nihilo needs for them (long version)

State: 24 Dec 2026, about 25 minutes of research. Marks behind facts:
**[V]** read by me at the linked source · **[C]** my own calculation or test (section 11) · **[S]** secondary source only · **[M]** from memory, not checked.
Maker figures (torque, battery life, payload) are the makers' claims; nobody here measured them.

## 1. Decisions

1. **Two actuator families, no more:** (a) TTL bus servos (Feetech STS, 7.4/12 V), (b) 24 V brushless joints with field-oriented control on CAN(-FD). Keep 48 V open by choosing pin-compatible parts (DRV8353 instead of DRV8323, 80-100 V FETs).
2. **ESP32-C3 = host/servo board, not a joint controller.** No motor-control PWM, no floating-point unit, 6 LEDC channels, CAN 2.0 only [V].
3. **ARM = the STM32G4 family (G431 as subset, G474 for own boards).** moteus uses G474 [V], KRC and Berkeley Humanoid Lite use G431 [V]. G474CBT6TR is the cheapest of the G4 parts I looked up ($3.60).
   *Foreign acceptance test for the translator:* the KRC actuator publishes source, schematic, parts list, Gerbers **and a prebuilt binary (61.8 kB) under MIT** [V]. It uses a small set: TIM2 centre-aligned, ADC1/2 + DMA, SPI1/3, FDCAN1 with classic frames, flash, DWT [V]. "An unmodified foreign firmware turns the simulated motor" proves more than our own firmware does. (Whether it runs on a model of ours is untested.)
4. **More than two copper layers and a free (round) outline come before any joint board.** moteus c1: 4, VESC 4.12: 4, KRC FOC v2.6: 6 layers; only a small-current SimpleFOCMini has 2 [V, counted in the Gerbers/PCB files].
5. **Write a small own rigid-body engine; MuJoCo is the referee.** A 50-line articulated-body algorithm agrees with MuJoCo to 3.2e-14 on the SO-101 [C]. Do not write a general contact solver.
6. **Firmware in the loop with MuJoCo is no longer unique** (physsim 0.1.0, Aug 2026 [V]). Unique is one source for real firmware + circuit + tolerances + battery + bus + heat + faults **and** factory files.
7. **Order of products:** arm driver + SO-101 twin → 24 V joint → six-axis arm of own joints → biped.

## 2. Robots and actuators read as evidence

| | Bus | Motor / joint current | Gearbox | Encoder | Driver, MCU | Communication | Main computer | Power / battery |
|---|---|---|---|---|---|---|---|---|
| **SO-101** (6 axes) [V] | 7.4 or 12 V | STS3215: 19.5 kg·cm @7.4 V, 30 kg·cm @12 V; stall 2.6 A @6 V, 3.3 A @7.4 V | metal spur gears 1:345 (leader 1:147/1:191/1:345) | 12 bit magnetic at the output | inside the servo (not verified) | TTL half duplex 1 Mbit/s | PC over USB | wall supply; driver board 9-12.6 V |
| **Berkeley Humanoid Lite** (0.8 m, 16 kg, < $5000) [V] | 24 V | 5010 and 6512 drone motors, limit 20 A, 0.0919 / 0.1176 N·m/A, 14 pole pairs | printed cycloid 15:1, 6811ZZ | AS5600 | B-G431B-ESC1 (STM32G431CB, L6387, STL180N6F7) | 4 × CAN 2.0 1 Mbit/s over USB | Intel N95, IMU BNO085 | 6S 4 Ah, about 30 min |
| **OpenArm 2.0** (7 axes per arm, 5.5 kg) [V/S] | 24 V | DM-J4310 2.5/7.5 A 3/7 N·m; DM4340 2.5/8 A 9/27 N·m; DM-J8009P 20/50 A 20/40 N·m | 10:1 / 40:1 / 9:1 | two 14 bit | integrated | CAN-FD 1/5 Mbit/s, 1 kHz | none on board | external 24 V |
| **moteus r4.11 / c1** [V] | 10-44 V / 10-51 V | 12 A uncooled, 32 A cooled, 100 A peak / 5, 14, 20 A | any | AS5047P + second input | G474 + DRV8353 + TPH2R506PL / G474 + DRV8323 + TPN19008QM | CAN-FD 5 Mbit/s | any | needs pre-charge above a few boards |
| **KRC actuator** (robot dog, 12×) [V] | 25.2 V | limit 7.1 A, trip 10 A, 0.30 N·m/A, 21 pole pairs | printed cycloid 9:1 | MT6816 | G431 + DRV8323RS + 6 × NTMFS5C628NL + 3 × 1 mΩ | classic CAN, MIT-style command | Raspberry Pi | 6S |
| **BPI-JC10** (Dec 2026) [S] | 48 V | 6 A rms / 28 A peak, 6/18 N·m | planetary | two | Fortior FU7512L (RISC-V) + FD6288Q | CAN-FD, MIT mode | - | - |
| **ToddlerBot** (30 joints, $6000) [V] | 14-19 V in, 12 V rails | Dynamixel; peak 14.8 V × 25 A = 370 W | integrated | integrated | integrated | TTL 2 Mbaud, 30 motors at 50 Hz | Jetson Orin NX | 4S; board with 4 × XT30, e-stop terminal, 7 TTL outlets, 2 × 12 V buck |
| **AGILOped** (1.1 m, 14.5 kg) [V] | 48 V | 10 × RMD X6-40, 18/40 N·m | planetary 1:36 | 16 bit | integrated | CAN 1 Mbit/s | Raspberry Pi 3B+ | 2 × (26.1 V, 4.5 Ah), 1.5-2.5 h |
| **K-Bot / RobStride** [S] | 48 V | RS02 7/17, RS03 20/60, RS04 40/120 N·m | planetary 7.75:1 / 9:1 / 9:1 | two | integrated | CAN | - | - |
| **Unitree G1 / GO-M8010-6** [V, maker] | 13S / 12-30 V | up to 120 N·m / 23.7 N·m | - / 6.33:1 | dual | integrated | not verified / RS-485 4 Mbit/s, ≤ 15 per bus | - | 13S 9 Ah, about 2 h |
| **VESC 4.12** [V] | - | 6 × IRFS7530, 2 shunts | - | - | STM32F405 + DRV8302 | CAN (SN65HVD232) | - | - |
| **MIT mini cheetah** [S] | 24 V | 17 N·m, 250 W, 40 rad/s | planetary | - | electronics not verified | CAN | - | - |

Sources: SO-101 https://github.com/TheRobotStudio/SO-ARM100 (Apache-2.0) · STS3215 data sheets https://core-electronics.com.au/attachments/uploads/sts3215-smart-servo-datasheet-translated.pdf , https://akizukidenshi.com/goodsaffix/ST-3215-C046%20SEPC.pdf , https://files.seeedstudio.com/Bazaar/product_pdf/108090023.pdf · driver board https://www.waveshare.com/wiki/Bus_Servo_Adapter_(A) · Berkeley https://arxiv.org/html/2504.17249v1 , https://github.com/HybridRobotics/Berkeley-Humanoid-Lite-Lowlevel , https://st.com/en/evaluation-tools/b-g431b-esc1.html · OpenArm https://abetomo.github.io/openarm/hardware/openarm-2.0/motor (a mirror of the project documentation), https://www.cnx-software.com/2026/09/30/openarm-2-0-an-open-source-7-dof-robot-arm-with-qdd-joints-bilateral-force-feedback-in-hand-camera/ , https://github.com/enactic/openarm · moteus https://github.com/mjbots/moteus · KRC https://github.com/KoshiroRobot/KRC-Actuator , https://circuitdigest.com/news/robot-dog-gets-12-homemade-actuators-each-with-a-custom-foc-driver-and-3d-printed-gearbox · BPI-JC10 https://www.opensourceforu.com/2026/12/bpi-jc10-brings-open-source-motor-control-to-robotic-joints/ · ToddlerBot https://arxiv.org/html/2502.00893v4 · AGILOped https://www.ais.uni-bonn.de/papers/ARM_2025_Ficht_AGILOped.pdf · K-Bot https://github.com/kscalelabs/kbot (the company closed in Nov 2025: https://mikekalil.com/blog/k-scale-labs-shuts-down/) · RobStride (reseller) https://openelab.io/blogs/learn/what-is-robstride03-qdd-60n-m-actuator · Unitree https://www.unitree.com/g1 , https://www.unitree.com/go1/motor · VESC https://github.com/vedderb/bldc-hardware · mini cheetah https://blogs.aalto.fi/jarivepsalainen/?p=134

What repeats across all of them:

* **The brushless joint is nearly always the same circuit:** Cortex-M4F at 170 MHz (exception: BPI-JC10 with a RISC-V part of Fortior), smart gate driver, six FETs, two or three low-side shunts, a magnetic angle sensor on the rotor (better designs: a second one at the output), an NTC, a CAN transceiver, one buck.
* **The command of a brushless joint is nearly always the same five numbers** (moteus has its own register protocol with the same quantities): position, velocity, kp, kd, torque feed-forward ("MIT mode"), in one 8-byte frame. KRC packs p ±12.5 rad in 16 bit, v ±100 rad/s, kp 0-500 in 12 bit, kd 0-5, torque ±3 N·m [V]; other makers use other ranges, so the ranges belong into the bus description.
* **Texas Instruments' brief for humanoids** (https://www.ti.com/lit/an/slla659/slla659.pdf) [V]: up to 70 joints, 48 V nominal (39-54 V), current loop > 10 kHz, PWM 8-32 kHz, position loop 1-4 kHz, CAN-FD or EtherCAT with at least about 8 Mbit/s, functional safety at least category 3 / PL d.
* **Two power facts that kill boards** (https://github.com/mjbots/moteus/blob/main/docs/guides/electrical-setup.md) [V]: many controllers together need an active **pre-charge**; and braking pushes energy back into the bus: if nothing takes it, the voltage "can increase without bound", first the CAN transceivers of *all* boards fail, then the FETs. A battery only helps below about 75-80 % charge. moteus limits regeneration in firmware (`max_regen_power_W`, flux braking). So the simulation must connect all joints to one real bus with a battery that can refuse current.
* **Heat decides behaviour:** ToddlerBot reports that rising motor temperature pushed the robot out of what its policy had learned and led to more falls [V].
* **Safety:** ISO 25785-1 (dynamically balancing robots) is still a committee draft (https://www.iso.org/standard/91469.html) [V]. Cutting power is not safe for a standing biped; each joint needs its own safe state.

### Firmware layers

| Layer | Runs on | Rate | Content |
|---|---|---|---|
| Current loop | joint MCU, interrupt | 15-30 kHz (moteus), 25 kHz (KRC), 10 kHz (Berkeley) | sample shunts in the PWM centre, Clarke/Park, PI, space-vector PWM |
| Position/impedance | joint MCU | 1-8 kHz | p, v, kp, kd, torque; limits, thermal model |
| Protection | hardware + MCU | < 10 µs / 1 kHz / 100-1000 ms | gate-driver fault, over-current, bus voltage, temperature, command time-out (KRC 500 ms, Berkeley 1000 ms) |
| Bus | joint ↔ hub | 100 Hz-1 kHz | command + answer per joint |
| Hub | host MCU or PC | 0.2-1 kHz | bus master, e-stop, power sequencing, IMU |
| Policy / planning | PC, Jetson | 25-50 Hz | learned policy, inverse kinematics |

### Bus budget [C] (worst-case bit stuffing, command + answer per joint, 80 % load)

| Bus | 6-7 joints | 12 joints |
|---|---|---|
| classic CAN 1 Mbit/s, 8 bytes (135 µs per frame) | 7: 423 Hz | 247 Hz |
| CAN-FD 1/5 Mbit/s, 8/16/24/32/48 bytes = 55/70/87/102/133 µs | 6: 850 Hz, 7: 729 Hz | 425 Hz |
| STS TTL bus 1 Mbit/s | 6: 1.48 ms = 676 Hz at most | 20 servos: 4.56 ms = 219 Hz |

Consequence: 1 kHz for a seven-axis arm needs two CAN-FD buses or fewer bytes; a humanoid needs four or more buses, or EtherCAT.

## 3. Parts

Numbers: LCSC number (stock; unit price in USD for one piece) from the public index https://jlcsearch.tscircuit.com on 24 Dec 2026 [V]. It lists parts in stock and can be old or incomplete (DRV8323RSRGZR is missing there although JLCPCB's own page says "InStock"). I opened JLCPCB's own part page for eight key parts (ESP32-C3-MINI-1, STM32G474CBT6TR, DRV8323H, DRV8323RS, AS5047P, BQ76952, BMI088, VL53L4CD): all eight say "InStock" [V]; I did not compare prices. Voltage limits marked † are from TI's product pages [V].

### 3.1 Tier 1: bus-servo controller board (needed for product 1)

| Class | First choice | Alternatives |
|---|---|---|
| MCU | **ESP32-C3-MINI-1-N4 C2838502** (23467; 3.06) | ESP32-C3-WROOM-02-N4 C2934560 (12555; 3.28), ESP32-C3FH4 C2858491 (22767; 2.19), ESP32-C3-MINI-1U C2911374; CH32V203C8T6 C3001172 (0.88), RP2040 C2040 (1.00), ESP32-S3-WROOM-1-N8R2 C2913204 (4.60) |
| Half-duplex buffer | **SN74LVC2G241DCUR C10430** (7283; 0.60) | 74LVC1G125GV C12518 (0.11), SN74LVC1G126DCKR C88039 (34409; 0.08), SN74LVC1T45 C7843 (0.08), TXS0108E C17206, 74HC126 C54561791 |
| USB-serial | **CH343P C2846043** (27575; 1.00) | CH340C C84681 (0.55), CP2102N C964632 (1.86) |
| Buck to 5 / 3.3 V | **TPS54331 C9865** (426997; 0.33, preferred part) | TPS54302 C311983 (0.26), AP63205 C2071056 (0.46), LMR33630 C841384 (0.74), TPS5430 C9864 (0.59, basic), TPS562201 C90061, SY8303 C97054; LDO AMS1117-3.3 C6186 (basic) |
| Current of the servo rail | **INA226 C49851** (0.76) | INA219 C87469, INA181A2 C2058784 (0.37) |
| Reverse polarity, load switch, e-stop path | **LM74502 C3236215** (8522; 1.10; 65 V †, load disconnect + over-voltage) | LM74700 C2941042 (2.74; ideal diode, 65 V †), TPS25940 C2155806 (1.28), TPS16630 C1849461 (2.69; 60 V, 0.6-6 A †) |
| Connectors | **XT30PW-M C431092** (79802; 0.39), servo socket B3B-XH-A C144394 (0.05), Type-C 16P C2765186 | XT60PW-M C98732 (0.60), XT30UPB-F C108769 (0.23), XT30PW-F C2913282 (0.34) |
| ESD, passives | USBLC6-2SC6 C2687116, SS14 C2480 (basic), 10 µH FXL0630-100-M C167223 (0.09), 47 µH FXL0630-470-M C475913 (0.10), 2 mΩ 2512 C2994640 | - |

### 3.2 Tier 2: brushless joint controller, 24 V, 10 A continuous / 20 A peak (product 2)

| Class | First choice | Alternatives |
|---|---|---|
| MCU | **STM32G474CBT6TR C5270356** (2345; 3.60) | STM32G474RBT3 C1235414 (5409; 4.06), STM32G474CBT6 C730123 (514; 4.55), **STM32G431CBT6 C529355** (407; 5.14; for the KRC test); STM32F405RGT6 C15742 (150; 4.50), GD32F405RGT6 C99031 (3792; 4.36), GD32F303CCT6 C116151 (28583; 1.41), STM32F103C8T6 C8734 (214933; 1.53, preferred) |
| Gate driver with three amplifiers | **DRV8323HRTAR C701783** (2300; 2.07; 65 V †) | **DRV8323RSRGZR C545497** (buck inside †, so a whole joint board needs no other regulator, as in KRC's parts list), DRV8323SRTAR C701784 (27), 48 V: **DRV8353SRTAR C701785** (1931; 4.45; 102 V †) |
| Gate driver, plain | DRV8300DRGER C3655801 (22918; 0.64; 100 V †) | DRV8300DPWR C3036056 (6337; 0.62), FD6288 clone C54423134, DRV8302 C79740 (4.84) |
| Driver with FETs inside (gimbal, gripper) | **DRV8313 C92482** (5143; 4.47; 65 V, 3 A peak †) | DRV8316CTRGFR C6602057 (71; 4.06; 40 V, 8 A peak †), DRV8316R-Q1 C5218859 (962; 8.12), MP6540H C5358239. **Not DRV8317** (C6022114): 24 V maximum †, a full 6S pack has 25.2 V |
| FET 60 V | **BSC014N06NS C113391** (29836; 1.51), **HYG025N06LS1C2 C2827231** (35003; 0.61) | NTMFS5C628NL C145537 (2017; 0.78), BSC016N06NS C454269 (1.15), CSD18532Q5B C882766, TPH2R506PL C2758656 (391) |
| FET 80-100 V (48 V bus) | **TPN19008QM C5354423** (3053; 0.60) | BSC030N08NS5 C501507, FDMS86181 C348548 (1.65), CSD19531Q5A C2760462, CJAC110SN10L C5144559 |
| Angle sensor | **AS5047P C962063** (8905; 5.38), **MT6816 C2991082** (1706; 3.02) | MT6835 C2932578 (7094; 4.91), MT6701 C3003196 (2874; 1.59), AS5600 C79815 (377; 1.55, I2C, slow), KTH7823 C20623409 (2.01), MA702 C3824726, TMAG5170 C3716101 (3.40) |
| Shunt, amplifier | **1 mΩ 3 W 2512 C2903470** (242484; 0.08), 1 mΩ 1206 C393098 (KRC) | 2 mΩ C2994640; INA240A1 C2060769 (5247; 0.94; 80 V, rejects PWM edges †), INA240A2 C2060768 |
| CAN-FD transceiver | **TJA1051T/3 C38695** (131856; 0.58), **TCAN1042V C485806** (17037; 0.71) | TCAN3414DR C22396693 (10546; 1.83; single 3.3 V supply †), TCAN1057AV C3235000 (0.56), TJA1044 C520388 (0.45), SIT1051AT/3 C5382551 (0.48), TCAN334G C189939; classic only: SN65HVD230 C12084; isolated: ISO1042 C1848126 |
| Bus protection | PESD2CAN C2687131 | NUP2105L C14486 |
| Buck from the bus | **LMR16030 C90665** (11753; 0.57; 60 V 3 A †) | TPS54360B C524806 (0.76), TPS54560B C1850354 (0.93; 60 V 5 A †), LMR38010 C5219310 (0.93; 80 V 1 A †), LM5164 C477928 (2.36; 100 V 1 A †), LM5017 C34355 (1.61), MAX15062A C2846801 (1.58); LDO TLV70233 C26833 (0.19) |
| Bus capacitors | 10 µF 50 V 1210 C77102 (0.23), 100 µF 50 V C3151829 or C165974 (KRC) | 4.7 µF 100 V 1210 C697607 (88633; 0.36), 100 µF 63 V C51953411 (0.18), 470 µF 63 V C47344187 (0.29), hybrid 100 µF 25 V C264047 (0.81) |
| Over-voltage | SMBJ33A C19077586 (preferred) | SM6T39A C1973162 |
| Temperature | NTC 10 k C13564, C415353 (KRC) | TMP117 C699536 |
| Connectors | XT30PW-M C431092, JST GH4 C189895, GH1.25-4P C3029379 (0.11) | XT30(2+2) (power + bus in one plug): no hit in the index |

### 3.3 Tier 3: power distribution and battery (product 3)

| Class | First choice | Alternatives |
|---|---|---|
| Battery monitor / protector | **BQ76952 C2862742** (7676; 2.99; 3-16 cells †: one part for 4S, 6S, 12S, 13S) | BQ76920 C2871396 (2169; 2.21; 3-5 cells †), BQ76930 C2862721 (4.85; 6-10 †), BQ76940 C368606 (4.28; 9-15 †), BQ77915 C2873309 (1.47; 3-5, stackable, no MCU needed †), BQ79616-Q1 C3682338 (9.27; 16 cells, stackable †) |
| Fuel gauge | BQ34Z100-R2 C7220642 (4.10) | from INA228 + firmware |
| Charger | **BQ25756 C19272232** (3506; 5.29; 70 V buck-boost, both directions †) | BQ24650 C53712 (2.90), CN3722 C77905 (1.02), BQ25798 C2876593 (2.91) |
| Hot swap / pre-charge | **LM5069-2 C111822** (10434; 5.19; 9-80 V, power limiting †) | TPS2490 C139631 (3.50), LM5060 C2676940 (5.5-65 V †) |
| Main switches | IPT015N10N5 C108964 (2366; 1.85; 100 V) | CRSS042N10N C410926 (0.76) |
| Current | **INA228 C2887910** (924; 5.45; 85 V, 20 bit, counts energy †) | ACS758-100B C82405 (9.40), CC6920-30A C2880434 (1.65) |
| Large buck (48/24 → 12/5 V) | LM5146 C3188679 (100 V controller †) | LM5116 C13755 (2.15), LM76003 C470958 |
| E-stop, watchdog, isolation | TPS3823-33 C7719 (0.46), relay HF2150-1A-24DE C31607 | STWD100 C46043 (0.39), ISO7721 C366164 (0.66), ADuM1201 C9669 |
| Connectors | XT60PW-M C98732, MR30 C19268036 | KF2EDG C441332, Molex 43045 C277721, WAGO 2601 C7472698 |

### 3.4 Sensors and robot networks

| Class | First choice | Alternatives |
|---|---|---|
| IMU | **BMI088 C194919** (8200; 6.80; the robust one), **LSM6DS3TR-C C967633** (10368; 1.52) | BMI270 C2836813 (2.37), LSM6DSO C2655100 (19534; 4.00) and C5122483 (2.02), LSM6DSOX C481766 (3.91), IIM-42652 C2988404, BNO055 C93216 (8.96). ICM-42688-P: only clones; BNO085: none |
| Force | **HX711 C6705483** (171963; 0.50; 10/80 Hz), **ADS1220 C48263** (10199; 2.23) | CS1237 C77801 (0.61), NAU7802 C2614351, six axes at once: ADS131M04 C2862562 (5.00) or C5121509 (3.57) |
| Time of flight | **VL53L4CD C3178291** (9395; 2.74), **VL53L5CX C3178303** (1745; 7.21; 8×8 zones) | VL53L8CX C7386355 (10.25); VL53L0X/L1X: none |
| Magnetic / proximity | TMAG5273 C7500517 (0.68) | MLX90393 C3716135 (fingertip force by magnet) |
| Current as a sensor | the joint's own shunts | INA240, INA228 |
| Network | MCP2518FD C626758 (1.51; CAN-FD for an ESP32-C3), RS-485 SP3485 C8963 (0.27, basic), THVD1450 C2671361 (1.30) | W5500 C32843 (2.83), LAN8720A C45223 (0.80), EtherCAT LAN9252 C2758355 (7.49), AX58100 C968587 (22.66); I2C multiplexer TCA9548A C130026 (0.81) |

### 3.5 Gripper

Same bus servo as the arm (SO-101 does this), or a DC gear motor with **DRV8876 C575551** (16385; 0.66; current output = grip force), AT8236 C2827823 (0.51), DRV8871 C75864 (1.69), DRV8833 C50506, TB6612FNG C141517, BTN8982TA C74175; steppers TMC2209 C2150710 (2.83), TMC5160A C516354 (6.00). Force from motor current or load cell + HX711/CS1237; object detection VL53L4CD.

### 3.6 Not sold by LCSC as far as the index shows

STS3215 and other servos, brushless motors, bearings, diametric magnets, load cells, force-sensing foil, XT30(2+2); also no hit for STM32G431CBU6, L6387, EG2134, STSPIN32G4, STDRIVE101. **So the library needs a class "bought elsewhere"**: supplier, order code, price, mass, geometry, electrical and mechanical model, but no assembly at the board factory. JLCMC sells bearings (https://jlcmc.com/product/C15/bearings) [V].

## 4. Simulation

### 4.1 Models and their parameters

| Element | Model | Parameters |
|---|---|---|
| Brushless motor | dq equations, sinusoidal back-EMF | R(T), Ld/Lq, kt, pole pairs, rotor inertia, cogging table (amplitude, order), iron loss, no-load friction |
| Inverter, switching | FET + body diode + dead time in the circuit solver | Rds(on)(T), gate charge, dead time, bus-loop inductance |
| Inverter, averaged | three controlled sources per PWM period + dead-time error + losses | the same, reduced; checked against the switching model |
| Gearbox | ratio, load-dependent friction (Stribeck + Coulomb + viscous), stiffness, backlash as a spring with dead zone between rotor side and joint side | from geometry and measurement |
| Bus servo | DC motor + P position loop with duty limit + rate-limited target + register file | see below |
| Battery | open-circuit voltage(charge) + R + one RC, charge switch that can open | cells, capacity, R; **shared by all joints** |
| Cable | R, L, contact resistance | length, gauge, connector |
| Heat | two nodes per motor (winding, housing), one per power stage | Rth, Cth |
| Encoder | quantisation, noise, offset, eccentricity (once-per-turn error), latency | data sheet + magnet placement tolerance |
| Chain | rigid tree | section 4.3 |

**Bus servo STS3215, numbers identified by others** (https://github.com/Rhoban/bam, Apache-2.0, paper https://arxiv.org/abs/2410.08650) [V]: 12 V: kt 2.23 N·m/A at the output, R 4.06 Ω, armature 0.028 kg·m², friction 0.20 N·m, viscous 0.0385, delay 4.1 ms, 4.94 rad/s. 7.4 V: 1.18, 2.48, 0.026, 0.0515, 0.060, delay 1-5 ms. Controller: P gain 32, error gain 0.166, duty ≤ 0.97, target rate 3400 steps/s. *Conflict:* these give 6.6 N·m at stall for 12 V, the data sheet says 2.94 N·m (30 kg·cm) [C]; gear losses or a current limit could explain it. **Must be measured on one servo ($13.89).**
SO-101's own MJCF uses damping 0.60, frictionloss 0.052, armature 0.028, kp 17.8, ±3.35 N·m, backlash ±0.5° [V].
Register addresses (address, bytes) from https://github.com/huggingface/lerobot/blob/v0.4.0/src/lerobot/motors/feetech/tables.py [V]: ID (5,1), Baud_Rate (6,1), Return_Delay_Time (7,1), Min_Position_Limit (9,2), Max_Torque_Limit (16,2), P_Coefficient (21,1), Protection_Current (28,2), Homing_Offset (31,2), Operating_Mode (33,1), Overload_Torque (36,1), Torque_Enable (40,1), Acceleration (41,1), Goal_Position (42,2), Lock (55,1), Present_Position (56,2), Present_Velocity (58,2), Present_Load (60,2), Present_Voltage (62,1), Present_Temperature (63,1), Moving (66,1), Present_Current (69,2). Current LeRobot calls the class `SerialMotorsBus` and uses sync_read/sync_write.

### 4.2 Three levels of fidelity (each fitted to the one below)

| Level | Step | Use | Length |
|---|---|---|---|
| **Switching** | 10 ns-1 µs | dead time, ripple, shoot-through, short circuit, bus ringing, shunt sampling point | milliseconds |
| **Averaged + real firmware** | one PWM period (40 µs at 25 kHz) | current loop, position loop, stall, faults, heat, one joint | seconds |
| **Reduced joint** (second-order + limits + delay + heat, fitted automatically) | 0.1-1 ms | whole robot, policies, hours of battery use | minutes |

Why the third level is needed [C]: 22 joints × 170 MHz = 3.7 G instructions per simulated second. One joint with real firmware is fine; a whole humanoid in every run is not.
The rigid-body part does not need small steps [C]: SO-101 with its servo loops differs by 0.002° after 0.5 s between 5 ms and 0.01 ms steps. So: circuit in µs, chain at 1 ms, exchanged once per ms (or per PWM period for one joint).

### 4.3 Smallest own rigid-body engine

* Articulated-body algorithm on a tree, revolute + prismatic + fixed joints, fixed base first, floating base (quaternion) second.
* Per joint: armature (rotor inertia × ratio²), viscous + Coulomb friction (implicit), limits as stiff spring-damper, the motor torque from the electrical side, optional rotor-side state for backlash and stiffness.
* External wrench on any body (scenario "push", "load"), payload as an extra body.
* Contact only as compliant points against a plane or box (foot, table, gripper pad). No general contact solver.
* Semi-implicit Euler with implicit joint damping. State in the existing pointer-free block so that snapshots and forks keep working.
* Size: a few hundred lines. My 50-line numpy version (no contact, limits, dry friction) agrees with MuJoCo 4.2.0 on `robotstudio_so101/so101.xml` over 300 random states to a relative **3.2e-14** [C].
* **Referee tests:** (1) acceleration for random states vs MuJoCo, limit 1e-9; (2) 1 s trajectories with friction and limits, limit 0.1°; (3) energy of an undamped pendulum; (4) mass matrix vs Pinocchio; (5) static holding torque vs formula.

### 4.4 Open programs: referees and companions

| Program | Version read | Licence | Formats | Use for Nihilo |
|---|---|---|---|---|
| **MuJoCo** | 4.2.0 (16 Dec 2026) | Apache-2.0 | MJCF, URDF | **referee and first export target.** `dcmotor` actuator (inductance, cogging, thermal resistance, LuGre friction) since 3.7.0, actuator/sensor delays since 3.5.0: exactly what our circuits can fill. One core: SO-101 546×, G1 (35 dof, 8 contacts) 64× real time [C] |
| **Pinocchio** | 4.1.0 | BSD | URDF, SDF, MJCF | second referee for dynamics and derivatives |
| Newton | 1.9.0 | Apache-2.0 | MJCF, URDF, OpenUSD | GPU training (MuJoCo Warp inside), later |
| Isaac Lab | 3.1.0 | BSD-3 | through importers | where many train policies; reached through MJCF/URDF |
| Genesis | 1.7.0 | Apache-2.0 | URDF, MJCF, USD | optional |
| Drake | 1.60.0 | BSD (bundles others) | URDF, SDF, MJCF | control design, optional |
| Gazebo (gz-sim) | - | Apache-2.0 | SDF, URDF | ROS world, optional |
| LeRobot | main | Apache-2.0 | - | **external acceptance test:** its drivers (feetech, dynamixel, damiao, robstride) and robots (SO101, OpenArm, Unitree G1) |

Links: https://github.com/google-deepmind/mujoco/blob/main/doc/changelog.rst · https://github.com/google-deepmind/mujoco_menagerie (SO-101, G1, ToddlerBot, Berkeley Humanoid models) · https://github.com/stack-of-tasks/pinocchio · https://github.com/newton-physics/newton · https://github.com/Genesis-Embodied-AI/Genesis · https://github.com/RobotLocomotion/drake · https://github.com/isaac-sim/IsaacLab · https://github.com/gazebosim/gz-sim · https://github.com/huggingface/lerobot/tree/main/src/lerobot/motors

**Formats:** MJCF first (carries motor electrics, delay, armature, friction and tendons), URDF second (nearly everything reads it; it has joint damping and friction but no motor model and no closed chains), USD through the converters of the others.

**Nearest neighbour:** physsim 0.1.0 (2 Aug 2026, MIT, https://pypi.org/project/physsim/) [V]: ESP32 firmware in lockstep with MuJoCo, diagnostics for AI agents; one board, no circuit solver, no factory files. A student project couples QEMU and Gazebo (https://qemu-gazebo-sim.github.io). Simulink/Simscape covers inverter, motor and battery commercially (https://www.mathworks.com/help/mcb/gs/modeling-switching-dynamics-in-inverter-using-simscape-electrical.html) [S], starting from block diagrams, not from a board. The old precedent for "real firmware compiled natively, in lockstep with physics" is PX4's software in the loop (https://docs.px4.io/main/en/simulation/) [S]; its users report a linear battery that ignores the load and no real motor-controller model (https://discuss.px4.io/t/px4-sitl-measure-time-in-the-air-as-a-product-of-power-consumption/16551) [S].

### 4.5 Sim-to-real: what people need and what a compiled twin adds

What they use today [V]:
* **Actuator identification.** PACE (https://arxiv.org/html/2509.06342) fits armature, damping, Coulomb friction, offset per joint + one global delay on the *real* robot; it states that iron and switching losses, temperature-dependent resistance, battery dynamics, field weakening and load-dependent gear losses are not modelled.
* **Randomisation.** Examples: motor strength 0.9-1.1, P gain 0.85-1.15, link mass 0.9-1.1, delay 0-100 ms (https://arxiv.org/pdf/2510.14454); policy 50 Hz, physics 200 Hz, delay 0-10 ms, PD 0.9-1.1, friction 0.3-1.2 (https://arxiv.org/pdf/2611.41643). The ranges are chosen by hand, as far as these papers show.
* **Learned actuator nets** (https://arxiv.org/abs/1901.08652): need data from the real robot.
* **Actuator reality shaping** (https://arxiv.org/abs/2607.02205): firmware makes the real joint behave like the simple simulated one (500 Hz, two-degree-of-freedom controller). Nihilo owns the firmware and can generate this.

What Nihilo can give that I found nowhere else:
1. Actuator model with torque-speed limit, delay **and jitter** (from the real firmware and bus schedule), voltage sag, heat: **computed from the design before hardware exists**, exported as MJCF `dcmotor` + delay.
2. Randomisation ranges **derived from part tolerances** (shunt 1 %, magnet offset, R at temperature, battery R) instead of guessed.
3. Faults no physics simulator has: bus wire cut, encoder lost, brown-out of one board, charge switch open while braking, e-stop during motion, one joint hot.
4. The reverse path: measured logs from the first arm correct the parameters of the design, and the factory files come from the same source.

## 5. Mechanics

| Part to generate | Made by | Checks |
|---|---|---|
| Servo bracket, link (box beam or tube + clamp) | FDM/MJF print; later CNC, sheet metal | stress at stall and e-stop torque, tip deflection, torsion, wall ≥ process minimum, layer direction |
| Joint housing with bearing seats | MJF PA12, CNC aluminium | bearing life (ISO 281), seat tolerance (metal H7; print: clearance from a printed gauge) |
| **Cycloid gearbox** (discs, pin ring, eccentric shaft, output carrier) | print + steel pins + bearings | contact and pin load, backlash, eccentric balance (two discs at 180°), assembly clearance |
| Planetary gearbox | print, later metal | tooth root/flank (VDI 2736 for plastics), assembly condition of the planets |
| Servo horn adapter | print, screwed to the supplied **metal** horn | never print the 25-tooth 5.9 mm spline |
| Magnet holder for the encoder | print | air gap, centring, run-out |
| Gripper fingers | TPU / print | grip force, opening |
| Base plate, board mounts, cable channel, strain relief | print, sheet metal | cable length and bend radius over the whole motion, connectors reachable |
| Fit gauge | print | calibrates clearance of *this* printer (SO-101 ships such gauges: `STL/Gauges`) |

General checks: safety factor (usual: ≥ 2 metal, ≥ 3-4 printed across the layers [M, no standard found]), deflection at the tool, self-collision over the range of motion, overhang ≤ 45°, screw engagement and inserts, and as **output**: mass, centre of mass and inertia of every body (density × volume + mass of the bought parts).

Process limits [V]: JLC3DP SLA ±0.2 mm below 100 mm, wall ≥ 0.8 mm; MJF/SLS PA12 ±0.3 mm, wall ≥ 1.0 mm; metal SLM ±0.2 mm, wall ≥ 1.5 mm (https://jlc3dp.com/ , https://jlc3dp.com/blog/3d-print-wall-thickness ; the pages disagree on SLA ±0.2/±0.3). PCB: 3.5 mil track/gap for 4-6 layers at 1 oz, 8 mil at 2 oz (https://jlcpcb.com/capabilities/); inner layers of 4-layer boards ½ or 1 oz (https://jlcpcb.com/help/article/jlcpcb-copper-weight).

**Cycloid first, planetary second:** the curve has a closed form, it prints well, and two projects publish measurements to compare with: Berkeley 15:1, about 90 % efficiency, 60 h of running, backlash = main static position error [V]; KRC 9:1, 1.96 N·m in → 10.6 N·m out = 62 % of ideal at peak load [V]. OpenCycloid: 20:1, 55 N·m peak, $319 (https://www.instructables.com/OpenCycloid-3D-printed-Open-Source-Robotic-Actuato). Load-induced deflection of plastic gears is poorly covered by VDI 2736 (https://link.springer.com/article/10.1007/s10010-017-0224-2).

## 6. Three products

### Product 1: Arm driver with a complete SO-101 twin (realistic in 30 h, including factory files)

12 V input (XT30, 9-12.6 V), sockets for six to eight STS3215 on one half-duplex bus at 1 Mbit/s, ESP32-C3-MINI-1 with USB-C, one switched servo rail with current measurement (six stalled 12 V servos draw about 16 A), a hardware e-stop input that drops the servo rail without the firmware, 5/3.3 V buck, printed box that bolts to the arm base. In the simulation the six servos answer the real register protocol, each with motor, gear friction, heat and the common rail, and move the SO-101 chain. The unmodified LeRobot driver talks to it through a pseudo-terminal and cannot tell the difference.
*Attacks:* one and six servos stalled, bus wire cut, two servos with the same ID, reversed supply, 9 V brown-out, servo at 70 °C, e-stop in motion.
*Accepted when:* LeRobot calibrates and moves the simulated arm unchanged; the trajectory agrees with MuJoCo within a stated limit; factory files pass all checks.
*New in the compiler:* bought parts off the board, cables, half-duplex bus, bodies + joints, own dynamics, MJCF import/export, serial port to the outside, actions "block", "load", "push", expectations "angle", "torque", "temperature".
*Parts:* tier 1. *Fallback if ESP32-C3 is late:* CH343P + buffer give the PC a direct hardware path to the bus (as the Waveshare adapter does) and the CH32V003, which has a single USART [M], supervises current and e-stop. At 48 MHz its USART hits 1 Mbaud exactly (48 MHz / 48).
*Why first:* the arm costs $122 in parts, the result can be held in the hand, and an independent program judges it.

### Product 2: Joint 24 (simulation and draft board realistic; release-quality factory files at risk)

Round board on the back of a 5010/6512 motor: 6S, 10 A continuous / 20 A peak, STM32G474 + DRV8323 + 6 × 60 V FET + 3 × 1 mΩ + AS5047P + CAN-FD, MIT-style command, NTC, hardware gate disable. Printed 15:1 cycloid with 6811 bearings (55 × 72 × 9 mm), about 20-25 N·m peak (20 A × 0.0919 × 15 × 0.9 = 24.8 N·m [C]), about 15 rad/s without load at 24 V.
*Attacks:* blocked rotor, phase short, encoder lost, bus time-out, braking with the battery disconnected, over-temperature, wrong magnet angle.
*Accepted when:* current-loop step response and stall torque match the formula; efficiency and torque come close to the published figures of Berkeley/KRC; the foreign KRC binary turns the simulated motor.
*New:* Cortex-M4F translator (Thumb-2 + single-precision unit; QEMU as referee), G4 peripherals (timers centre-aligned with break and dead time, injected ADC, DMA, SPI, FDCAN, CORDIC, flash, DWT), 4-6 copper layers, round outline, large-current copper with heat, motor/inverter/gearbox models, gearbox generator.
*Parts:* tier 2.
*Risk:* the layout. Power loop, Kelvin shunts, thermal vias and four to six layers are the hardest layout task so far.

### Product 3: Six-axis arm of own joints (in 30 h only data model + system simulation)

About 600 mm reach, 1-2 kg payload, 24 V, six joints in two sizes on CAN-FD, power board (BQ76952, pre-charge, fused outputs per branch, two-channel e-stop, brake resistor or regeneration limit), hub with USB/Ethernet, IMU in the base, gripper with current-based force, cables through the joints, policy at 50 Hz from a PC.
*New:* several boards and firmwares in one product, wiring loom, bus schedule, whole-robot power budget, reduced joint models, collision over the range of motion, strength of links.
*Parts:* tiers 1-3.
**After it:** a biped (12 joints, floating base, ground contact, reduced models fitted from product 2), then arms on it.

## 7. Data model: what to prepare now

Today (HEAD 6b81c3b, read only): `Design` has exactly one `board`, one `firmware`, one `enclosure`, one `ground`; `mcu()` returns the first MCU; `Part` has no board; `Layer` is `{ Top, Bottom }`; `Interface` has no SPI, CAN, RS-485, encoder, three-phase PWM, SWD; `PartClass` has no motor, servo, battery, gearbox, bearing, cable; `Body` is a box without mass; `units.rs` lacks N, N·m, rad/s, kg·m², N/m, T; `Action` has Set/Pulse/Send/Ambient; `Expectation` has no angle, torque, temperature; `Fidelity` is Fast/Exact; `node` repeats the *same* firmware in a chain; the word `harness` already means the simulated outside world (use `loom` or `cable`).

```rust
struct Product { boards: Vec<Board>, firmwares: Vec<Firmware>, parts: Vec<Part>, looms: Vec<Cable>,
                 buses: Vec<Bus>, bodies: Vec<Body>, joints: Vec<Joint>, stops: Vec<StopChannel>, .. }
enum Place { OnBoard(BoardId, Pose2), OnBody(BodyId, Pose3), Bought(BodyId, Pose3), Outside }
struct Board { id, layers: Vec<Copper>, outline: Vec<Curve>, cutouts, body: BodyId, pose: Pose3, ground: NetId }
struct Firmware { id, mcu: PartId, source, per_unit: Vec<Calibration> }      // ID, encoder offset, zero, kt
struct Cable { id, ends: Vec<(PartId, PinMap)>, wires: Vec<Wire /*gauge, length*/>, over: Vec<JointId> }
enum BusKind { TtlHalfDuplex { baud }, Rs485 { baud }, CanFd { nominal, data }, EtherCat }
struct Bus { kind, nets, nodes: Vec<(PartId, Address)>, terminated_at, schedule: Vec<Frame>, max_load }
struct Body { id, solids, parts, mass, com, inertia /* derived, or given with its source */ }
struct Joint { id, parent, child, axis, kind, limits /*angle, speed, torque*/, drive: Option<Transmission>, safe: Safe }
struct Transmission { motor: PartId, ratio, efficiency, stiffness, backlash }
enum Safe { Coast, Damp, Hold, Brake }
struct StopChannel { input: PinRef, cuts: Vec<Cut /*supply | gate disable*/>, within: Duration }  // hardware path, no firmware
enum Fidelity { Fast, Exact, Reduced }
```

Must be there from the start, because it touches every file:
1. several boards, MCUs, firmwares; every part has a place (board, body, bought, outside); one product with one board stays as short to write as today;
2. ids for board/body/joint in every report entry;
3. mass on every part, density on every material; units N, N·m, rad/s, kg·m², N/m;
4. n copper layers, free outline;
5. cables as parts with resistance, length and pins; buses with addresses, termination and time budget;
6. joints with limits, transmission and **safe state**; stop channel that is proven without firmware;
7. power budget over the whole product: sum of I²R + torque × speed / efficiency + electronics, simultaneity, battery sag, regeneration with and without a battery that accepts it;
8. scenario actions push/load/block/cut-wire/stop, expectations angle/speed/torque/temperature/pose/time-to-stop;
9. third fidelity level with a recorded error against the level below;
10. calibration data per unit.

Can wait: EtherCAT, floating base, contact, USD, CNC and sheet metal, functional-safety documents.

## 8. Licences: read, copy or keep away

| Free to reuse with notice | Read only |
|---|---|
| moteus, MuJoCo, LeRobot, BAM, SO-ARM100, Genesis, Newton, Gazebo, OpenArm software (Apache-2.0); KRC (MIT); Pinocchio, Drake, Isaac Lab (BSD); Berkeley Humanoid Lite code (MIT) | VESC hardware and Berkeley hardware (CC BY-SA: derived work stays CC BY-SA); OpenArm hardware, K-Bot hardware (CERN-OHL-S: same); K-Bot software (GPLv3) |

## 9. Other published facts worth keeping

* OpenServoCore (https://hackaday.io/project/205641-openservocore): CH32V006 + H-bridge turns an MG90S into a smart bus servo for $4.50-6.50 per joint [V]. **A possible small own product on our present MCU family** (joint servo with own firmware).
* K-Bot's hands use "the same 48 volt power and CAN bus lines" as the rest of the body [V].
* SO-101 price: follower $121.94, both arms $229.88 in parts [V].

## 10. Not verified

* ODrive's figures (its pages gave no data), electronics of the mini cheetah, Unitree G1's internal bus, K-Scale's power board, what is inside an STS3215.
* STS3215 torque at 12 V (data sheet and published fit disagree by more than 2×).
* LCSC stock and prices against LCSC itself (mirror of unknown age).
* Current rating of XT30/XT60 plugs, CNC and sheet-metal tolerances and prices, safety factors for printed parts.
* Isaac Lab's default randomisation ranges; EtherCAT in Berkeley's larger humanoid.
* That the KRC binary can run on a model of ours. The 30-hour judgements are my estimate.
