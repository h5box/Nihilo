# Humanoid Robot Parts List (40 parts)

Forty stocked, datasheet-backed parts not currently in `registry/`, covering the nine subsystems a 48 V humanoid robot needs. Built top-down in green batches of 5–8 after pushing this list.

## 1. Joint power stages (24–60 V, 10–40 A: gate drivers, MOSFETs, shunts, current amps, brakes)
1. **TI `UCC27282DRCR`** (`gate-driver/ucc27282`) — 100 V, 3 A half-bridge gate driver with hardware shoot-through interlock and enable pin for 48 V brushless joint inverters.
2. **TI `LM5106MMX/NOPB`** (`gate-driver/lm5106`) — 100 V half-bridge gate driver with single-PWM input and resistor-programmable dead-time (`RDT`) for joint power legs and active brakes.
3. **Toshiba `TPH2R608NH`** (`transistor/tph2r608nh`) — 75 V, 150 A, 2.6 mΩ SOP-Advance N-MOSFET minimizing conduction loss in 48 V / 40 A hip and knee inverters.
4. **ST `STL110N10F7`** (`transistor/stl110n10f7`) — 100 V, 80 A, 4.8 mΩ PowerFLAT 5×6 N-MOSFET giving 100 V headroom for 13S–16S regenerative-braking bus spikes.
5. **Vishay `WSK2512`** (`resistor/wsk2512`: 2/20 mΩ stocked) — 4-terminal Kelvin-sense metal-strip shunts eliminating solder-joint resistance error in 40 A FOC phase-current measurement.
6. **TI `INA241A1IDR`** (`monitor/ina241a`) — -5 V to +110 V bidirectional enhanced-PWM-rejection current-sense amplifier surviving 48 V regenerative spikes beyond `INA240`'s 80 V limit.
7. **TI `DRV110APWR`** (`motor-driver/drv110`) — Peak-and-hold PWM solenoid driver cutting electromagnetic joint-brake holding power and coil temperature rise by over 60 %.
8. **TI `TPS1H100BQPWPRQ1`** (`power/tps1h100`) — 40 V, 4 A smart high-side switch with adjustable current limit and open-load/short diagnostics for 24 V joint brakes and sub-rails.

## 2. Absolute encoders for hollow shafts
9. **MPS `MA732GQ-Z`** (`encoder/ma732`) — 14-bit SPI/ABZ/PWM magnetic angle sensor with `BCT` side-shaft elliptical correction for hollow-shaft humanoid joints (`MA732GQ-Z` stocked; `-P` out of stock).
10. **ams-OSRAM `AS5048A-HTSP-500`** (`encoder/as5048a`) — 14-bit daisy-chainable SPI + PWM magnetic rotary encoder for redundant gearbox-output angle sensing.
11. **MagnTek `MT6825GT-STD-R`** (`encoder/mt6825`) — 18-bit (`0.0014 deg`) SPI/ABZ/UVW magnetic encoder for zero-backlash harmonic and cycloid actuator output shafts.

## 3. Strain gauges and bridge front-ends
12. **Vishay Micro-Measurements `C4A-06-235SLA-350-39P` & `CEA-06-250USA-350`** (`sensor/strain-gauge`) — 350 Ω linear bending and 4-element 45° shear/torsion full-bridge metal-foil strain gauges for link and shaft torque sensing.
13. **TI `INA849DR`** (`analog/ina849`, replacing `INA333` which is already in `analog/instrumentation`) — Ultra-low-noise (`1 nV/rtHz`), 28 MHz high-bandwidth (`8..36 V`) instrumentation amplifier for fast dynamic 6-axis force/torque bridges.
14. **TI `INA826AIDR`** (`analog/ina826`) — Wide-supply (`3..36 V`) instrumentation amplifier with ±40 V input over-voltage protection for rugged limb and ankle strain bridges.
15. **TI `ADS1232IPWR`** (`analog/ads1232`) — 24-bit 2-channel bridge delta-sigma ADC with integrated 128× PGA and 80 SPS mode for dual-axis wrist and ankle torque cells.
16. **TI `ADS124S08IRHBR`** (`analog/ads124s08`) — 24-bit 12-channel 4 kSPS multiplexed PGA ADC with internal 2.5 V reference and dual programmable IDACs for 6-axis force/torque (F/T) sensor arrays.
17. **TI `REF3425IDBVR` & `REF3425TIDBVR`** (`power/ref3425`) — 2.5 V, ±0.05 %, 6 ppm/°C series voltage references (both EN/Kelvin and LT1790-compatible pinouts) for low-drift ratiometric strain bridges and 24-bit ADCs.

## 4. Contact and pressure under a foot and in a finger
18. **Interlink Electronics `30-81794` (FSR 402)** (`sensor/fsr402`) — 12.7 mm circular force-sensing resistor (`0.2..20 N`) for fingertip grasp and light-touch contact detection.
19. **Honeywell `MPRLS0025PA00001A`** (`sensor/mprls`) — 0–25 psi ported 24-bit I2C MicroPressure sensor embeddable in elastomer fingertips for soft tactile force sensing.
20. **TE Connectivity `MS5837-30BA`** (`sensor/ms5837`) — 0–30 bar waterproof gel-filled 24-bit I2C pressure sensor for potted foot-sole load and high-force tactile arrays.
21. **Vishay `VCNL4040M3OE-H5`** (`sensor/vcnl4040`) — Integrated 940 nm IR proximity (0–200 mm) and ambient-light I2C sensor (tall interposer variant; `-H3` obsolete) for pre-contact fingertip grasp sensing.
22. **Omron `D2F-01L`** (`switch/d2f-01l`) — Low-force snap-action microswitch (30 VDC, 1M+ cycles) for deterministic heel/toe foot-strike contact and joint end-stops.

## 5. Fast IMUs
23. **ST `ISM330DHCXTR`** (`imu/ism330dhcx`) — Industrial 6-axis IMU up to 6.66 kHz ODR (±16 g, ±4000 dps, -40..105 °C, SPI/I2C) for high-bandwidth torso balance control and vibration rejection.
24. **ST `LSM6DSV32XTR`** (`imu/lsm6dsv32x`, replacing login/NDA-gated TDK `ICM-42686-P`) — High-impact 6-axis IMU (±32 g accel, ±4000 dps gyro, up to 7.68 kHz ODR) that survives foot-strike shocks without clipping.
25. **Bosch `BMI323`** (`imu/bmi323`) — Low-power 16-bit 6-axis IMU up to 6.4 kHz ODR (16-bit registers, SPI/I2C) for distributed limb-segment orientation and motion-wake interrupts.

## 6. 48 V battery and protection
26. **TI `LM74800QDRRRQ1`** (`power/lm74800`, active stocked Q1 reel; commercial `LM74800MDRRR` OOS) — 65 V ideal-diode and back-to-back N-FET load-switch controller with reverse-polarity, OVLO, and floating RTN pad for the 48 V main pack.
27. **TI `LM5060MM/NOPB`** (`power/lm5060`) — 5.5–65 V high-side protection and charge-pump gate controller with programmable UVLO/OVP and latching VDS fault timer for 48 V power rails.
28. **Littelfuse `SMDJ58A-T7` & `SMDJ48A`** (`diode/smdj`) — 3000 W DO-214AB TVS diodes doubling surge clamping energy over `SMCJ` for 48 V regenerative-braking load dumps.
29. **TI `BQ7694203PFBR` & `BQ7694204PFBR`** (`battery/bq76942`, stocked SPI+CRC-8 variants with 5 V / 3.3 V REG1; base `BQ76942PFBR` OOS) — 3-to-10-series cell BMS monitor and protector filling the 10S pack gap between `BQ76930` and `BQ76952`.
30. **Littelfuse `0456` Nano2 High-Current DC SMD Fuses** (`fuse/nano2-hv`: `0456020.ER` 20 A / 125 VDC, `0456030.ER` 30 A / 125 VDC, `0456040.DR` 40 A / 60 VDC) — High-current DC SMD fuses for 48 V trunk and joint buses (above `fuse/0451`'s 15 A max).

## 7. 48 V to 12, 5, and 3.3 V wide-Vin bucks
31. **TI `LMR38020SDDAR`** (`power/lmr38020`) — 4.2–80 V input, 2 A synchronous buck (HSOIC-8-EP) stepping 48 V pack power with 80 V regen margin down to 12 V or 5 V.
32. **TI `LMR51606XDBVR`** (`power/lmr51606`, replacing OOS `LMR36520ADDAR` while avoiding existing `power/tps54560b`) — 4–65 V input, 600 mA, 400 kHz PFM synchronous buck (SOT-23-6) generating local 5 V or 3.3 V logic rails on joint controller boards.
33. **TI `LM5018MRX/NOPB`** (`power/lm5018`, replacing OOS `LM5163DDAR`) — 7.5–100 V input, 300 mA COT forced-CCM synchronous buck (HSOIC-8-EP) supplying 12 V gate-drive bias rails through 100 V bus transients.

## 8. Connectors that stand vibration
34. **Amass `XT90S-F.G.Y`** (`connector/xt90s`) — 500 V DC anti-spark main battery connector (30 A UL1977 / 45 A max 10 AWG, 60 A peak) with integrated `5.6 Ω` pre-charge resistor protecting 48 V bus capacitors on hot-plug.
35. **Amass `MR60-M.G.Y` / `MR60-F.G.Y`** (`connector/mr60`) — 3-pin in-line 5.5 mm pitch shrouded motor-phase connector (20 A UL1977 / 35 A max 12 AWG, 40 A peak, 500 V DC) scaling beyond `MR30`.
36. **Molex `Micro-Fit 3.0` (`0430450400`)** (`connector/micro-fit-3`) — 4-circuit 3.0 mm pitch positive-locking dual-row right-angle PCB header (8.5 A / 600 V) for vibration-proof 48 V power and CAN harnesses.

## 9. Sound, light, and fans
37. **TI `TPA3116D2DADR`** (`amplifier/tpa3116d2`) — 4.5–26 V, up to 2×50 W Class-D speaker amplifier for intelligible humanoid voice output directly from the 12 V or 24 V rail.
38. **Microchip `EMC2301-1-ACZL-TR`** (`motor-driver/emc2301`) — I2C SMBus 25 kHz PWM cooling-fan controller with closed-loop RPM tachometer and stall alarm for torso compute and joint cooling.
39. **Lumissil `IS31FL3194-CLS2-TR`** (`logic/is31fl3194`) — 3-channel I2C constant-current RGB LED driver with autonomous breathing/pattern engine for humanoid status indicators.
40. **OPSCO `SK6812`** (`led/sk6812`) — Single-wire addressable 5050 RGB status LED with 1 kHz PWM refresh for daisy-chained head and torso status rings.
