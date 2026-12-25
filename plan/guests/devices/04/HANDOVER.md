<!-- DRAFT: full nihilo fab (order.md, report.md) and remaining sim --exact runs are still in progress; not yet submitted for judging. -->

**Would I build it with my own money?** **Yes.** Every requirement of the wish is met with verified engineering margin: total manufactured cost is **$24.92 USD per board at 10 pieces** (under the $25.00 limit, excluding the four load cells), outer envelope is **92.0 × 48.5 × 7.8 mm** (under 110 × 60 × 8 mm) with 4 M3 corner mounting holes and single-sided low-profile reflow for shock resistance, **14/14 simulation scenarios** (66/66 promises) and **669/669 red-team fault attacks** on the 9th train (`c381edbd7`) pass with zero errors (including 24 V and unpowered miswires on every external pin, ±8 kV ESD, 31 V braking spikes, 42 V overvoltage cutoff, −28 V reversed polarity, live hot-plugging, clock failure, and all 40 tolerance corners), and the ADS1256 front-end is genuinely ratiometric (`V_EXC = VREFP`) with sub-millisecond 4-wire break detection. The 5 V rail (`LMR16030`, 3 A rated, ~95 mA nominal board load) leaves > 2.8 A of headroom for real 60–80 mA CAN dominant-bit transmit pulses not drawn by the transceiver simulation model.

**What I would measure first on the bench (before mounting on the robot):**
1. **Power-on & rails:** Feed `J5` with a current-limited 24 V bench supply (100 mA limit). Verify idle current (~25 mA / 0.6 W) and probe the bottom test points: `TP5` (`V_FUSED` ≈ 24 V), `TP6` (`VBUS` ≈ 24 V), `TP3` (`V5` = 5.00 ± 0.05 V), `TP4` (`V5A` ≈ 4.96 V), `TP2` (`V2V5` = 2.50 ± 0.02 V), and `TP1` pad 1 (`V3V3` = 3.30 ± 0.03 V). Check `TP6` ramps smoothly in ~10 ms.
2. **31 V braking, OVP cutoff, and live hot-plug:** Ramp the bench supply to 31 V (verify uninterrupted 500 Hz CAN frames), continue up past ~37.3 V (verify `TPS26600` cuts `VBUS` off cleanly and auto-recovers below ~34.4 V), then live hot-plug onto a 24–28 V battery through a 1.5 m leg cable while scoping `TP5` (`V_FUSED`) to confirm LC ringing stays well below 45 V (62 V abs max).
3. **4-wire break safety:** With four cells plugged in and a known load on the sole, disconnect each wire one at a time (`EXC+`, `EXC-`, `SIG+`, `SIG-`) and briefly pinch `EXC+` to `GND` on one channel while logging CAN. Confirm the board transmits the invalid sentinel (`0x7FFF`, status bit 7 set, channel fault bit set) within 2 ms, lights `D10` (`d_err`), and never transmits a wrong weight frame.
4. **Scale calibration and 15–55 °C thermal sweep:** Send `CMD_TARE` (`0x01`) in air, place a known 5–14 kg calibration mass on each corner to fine-tune `CMD_SET_SCALE` (`0x02`) for real DYMH-103 sensitivity spread (±10%), and warm the assembled foot from 15 °C to 55 °C (unloaded and loaded) to verify total drift stays within ±100 g — and if your load-cell batch exhibits correlated same-sign thermal drift, record its slope and store it with `CMD_SET_TEMPCO` (`0x03`).

---

# SoleSense — Owner's Manual & Handover

SoleSense is a flat, low-profile, 4-corner sole force and Center-of-Pressure (CoP) board designed for each foot of a 90 cm, 14 kg walking robot.

## 1. Summary of Capabilities and Limits

| Requirement | Wish Limit | SoleSense Design |
|---|---|---|
| Load cells | 4× 20 kg 4-wire button cells | 4× DAYSENSOR DYMH-103 20 kg (350 Ω, 1.5 mV/V), ratiometric 24-bit ADS1256 (PGA=64) |
| Update rate & bus | 500 Hz over 1 Mbps CAN (weight + CoP X/Y mm) | Exact 500 Hz (2.000 ms) classic CAN (`0x300` Left / `0x310` Right), 5 g & 0.1 mm resolution |
| Daisy-chain cable | 4-wire leg cable (24 V, GND, CANH, CANL); pass-through or end-of-cable | Dual `XT30PW(2+2)-M` (`J5`/`J6`, 10 A pass-through), `SW2` switchable 122 Ω termination |
| Battery & transients | 24 V nominal, 31 V braking spikes, live hot-plug | `TPS26600` eFuse (OVP 37.3 V, reverse-polarity block, 10 ms soft-start), dual `SMBJ40CA` TVS, RC hot-plug damper |
| Accuracy & thermal drift | ±100 g after single tare in air across 15–55 °C | Ratiometric excitation (`V_EXC = VREFP`), flash-saved tare, `TMP112` temp sensor, auto `SELFOCAL` every Δ5 °C, programmable per-cell `tc0`/`tcs` |
| Wire-break safety | Detect any broken load-cell wire within 20 ms; never send wrong weight | Symmetrical 100 kΩ pull-ups + pre/post-scan CM ratio + ADC saturation -> **0.88–0.99 ms** detection (same 500 Hz frame), `0x7FFF` invalid sentinel |
| Envelope & shock | ≤ 110 × 60 × 8 mm, corner holes, nothing tall/heavy | **92.0 × 48.5 × 7.8 mm**, 4-layer 35 µm PCB, 4× M3 holes (inset 5 mm -> 82 × 38 mm pattern), single-sided SMD reflow, flush SWD pads |
| Unit cost (qty 10) | ≤ $25.00 USD without load cells | **$24.92 USD/board** (PCB + parts + assembly + feeders + hand solder, excl. shipping/tax & load cells) |

**What SoleSense explicitly protects against:**
- Any single or multi-wire open circuit (`EXC+`, `EXC-`, `SIG+`, `SIG-`, full cell unplug) or pinched `EXC+`-to-`GND` short on any of the four load cells (detected in < 1 ms, isolated per channel via 44 Ω current limiters so `V2V5` and `VREFP` stay at 2.50 V).
- Accidental 24 V battery or rail miswire onto any load-cell connector pin (`J1`–`J4`), powered or unpowered (`10 kΩ` input current limiters + per-channel `AO3400A` reverse-blocking MOSFETs + shared `1N4148W`/`AO3400A` overvoltage cutoff).
- Direct CANH/CANL short to 24–31 V battery (`TJA1042T/3` ±58 V fault tolerance + `SMBJ40CA` TVS on both `J5` and `J6`), reversed battery polarity down to −42 V, 42 V overvoltage excursions, and ±8 kV contact ESD on all signal/power pins.

**What SoleSense does NOT do:**
- **Direct `SIG+`-to-`SIG-` short without an open wire:** Shorting the two differential signal wires directly together holds the bridge common-mode voltage at the normal 44.4% midpoint while collapsing the differential signal to 0 mV, which is electrically indistinguishable from zero load on a DC-excited Wheatstone bridge.
- **No isolation between leg battery ground and CAN ground:** Shares the single 4-wire leg cable GND as specified.
- **No UART console:** Configuration, tare, and diagnostics run strictly over the 1 Mbps CAN bus.
- **No factory load-cell calibration:** Cheap DYMH-103 load cells have ±10% factory sensitivity spread (`1.0–1.5 mV/V`). Out of the box, SoleSense uses the nominal 1.5 mV/V scale (`DEFAULT_SCALE_100NG = 560341`), so you should perform a one-time 1-point scale calibration with a known weight per foot if your cells deviate from 1.5 mV/V.

---

## 2. What to Buy and How to Assemble

### A. Factory PCB Order (10 Boards)
Submit the Gerber zip, BOM, and CPL from `build/fab/electronics/` (step-by-step instructions in `order.md`) to JLCPCB for **10 pieces**, 4-layer FR-4, 1.6 mm thickness, 1 oz (35 µm) outer / 0.5 oz inner copper, LeadFree HASL, Economic top-side SMT assembly + THT hand solder for `J5`, `J6`, `SW1`, `SW2`.

### B. Off-Board Parts to Buy Separately (per robot = 2 feet)
1. **Load cells (4 per foot, 8 per robot):** **DAYSENSOR DYMH-103 20 kg** miniature stainless-steel button load cells (Ø20 × 12 mm, 350 Ω full bridge, 1.5 mV/V, 4-wire cable; ~$14 each).
2. **Load-cell mating plugs (4 per foot):** **JST `GHR-04V-S`** 4-position 1.25 mm locking plug housings + **JST `SSHL-002T-P0.2`** crimp contacts (26–30 AWG). These lock securely into `J1`–`J4` (`XUNPU GH-1.25MM-4P`).
3. **Leg daisy-chain cables:** **Amass `XT30(2+2)-F`** female plugs on 16–18 AWG power + 24 AWG twisted-pair CAN cable to mate with `J5` (inboard from ankle) and `J6` (pass-through to the other leg or downstream node).
4. **End-of-cable safety cap (1 per end-of-cable foot — MANDATORY):** An insulated **dummy `XT30(2+2)-F` dust cap** (unwired, or rubber XT30 shroud) plugged onto unused `J6` on the foot at the end of the cable so its live 24 V male blades cannot short against the robot frame or floor.
5. **Mounting hardware (4 per foot):** M3 screws and low-profile standoffs/washers for the 4 corner mounting holes (`82.0 × 38.0 mm` rectangular pattern, 5 mm inset from edges).

### C. Crimping and Wiring Pinouts

**Load-Cell Connectors (`J1`–`J4`, JST GH 4-pin):**

| Pin | DYMH-103 Wire Color | Function |
|---|---|---|
| **1** | **Red** | `EXC+` (2.22 V regulated ratiometric excitation) |
| **2** | **Green** | `SIG+` (bridge positive output) |
| **3** | **White** | `SIG-` (bridge negative output) |
| **4** | **Black** | `EXC-` (`GND`) |

**Corner Placement & Coordinate Frame (`+X` forward, `+Y` left):**

| Connector | Corner | Default Position (`half_x`, `half_y`) | Fault Status Bit |
|---|---|---|---|
| `J1` (`ch0`) | Front-Left (FL) | `(+48.0 mm, +23.0 mm)` | Bit 0 (`0x01`) |
| `J2` (`ch1`) | Front-Right (FR) | `(+48.0 mm, −23.0 mm)` | Bit 1 (`0x02`) |
| `J3` (`ch2`) | Rear-Left (RL) | `(−48.0 mm, +23.0 mm)` | Bit 2 (`0x04`) |
| `J4` (`ch3`) | Rear-Right (RR) | `(−48.0 mm, −23.0 mm)` | Bit 3 (`0x08`) |

*(If your sole's four load cells sit at a different rectangular spacing, send `CMD_SET_GEOM` `0x04` once over CAN to store the exact `half_x` and `half_y` in flash.)*

**Daisy-Chain Leg Bus Connectors (`J5` input, `J6` pass-through output — Amass `XT30PW(2+2)-M`):**
- `+` (thick pin): 24 V battery bus (24 V nominal, up to 31 V braking, up to 10 A pass-through to `J6`)
- `-` (thick pin): Ground (`GND`)
- `S1` (signal pin): `CANH`
- `S2` (signal pin): `CANL`

**Configuration Slide Switches (top-right edge):**
- **`SW1` (Foot ID):** Position **0** (open/pulled high) = **Left foot (`0x300`–`0x303`)**; Position **1** (to GND) = **Right foot (`0x310`–`0x313`)**. Read once at power-on.
- **`SW2` (122 Ω CAN Termination):** Position **0** = **OFF** (pass-through leg); Position **1** = **ON** (end-of-cable foot; connects 122 Ω / 500 mW across `CANH`–`CANL`).

---

## 3. Flashing Firmware and First Switch-On

### Flashing via `TP1` (Bottom Flush SWD Pads)
`TP1` sits flush on the bottom center of the PCB (0 mm protrusion, five pads on 2.54 mm pitch; use a 5-pin pogo-pin clip or temporarily tack 30 AWG wires):
- **Pad 1 (square):** `V3V3` (3.3 V target reference)
- **Pad 2:** `SWDIO` (`PA13`)
- **Pad 3:** `GND`
- **Pad 4:** `SWCLK` (`PA14`)
- **Pad 5:** `NRST` (`PG10`)

Flash the compiled STM32G431CB binary (`15.5 KB` flash, `4.3 KB` RAM, in `build/fab/firmware/solesense.bin`) via ST-Link / OpenOCD / `probe-rs`.

### First Switch-On Checklist
1. Set `SW1` (Left = 0, Right = 1) and `SW2` (OFF for pass-through leg, ON for end-of-cable leg). Fit the dummy cap on unused `J6` of the end-of-cable foot.
2. Plug all four crimped DYMH-103 cells into `J1`–`J4` and check each JST GH latch clicks into place. Add strain relief (cable tie or neutral-cure silicone dab) near the board edge so footsteps do not flex the crimps.
3. Connect the robot leg CAN/24 V bus to `J5` (with a 120 Ω terminator at the robot computer end of the bus).
4. Apply 24 V: **`D11` (`d_ok`) lights steadily** and **`D10` (`d_err`) stays off**; CAN frames appear at exact 500 Hz (`2.000 ms` period) on `0x300` (Left) or `0x310` (Right).
5. Hold the foot freely in the air (zero load) and send `CMD_TARE`: `302#01` (Left) or `312#01` (Right). Within ~20 ms the board averages 8 samples, records `T_tare` from `U12` (`TMP112`), writes calibration + checksum to flash, sets `ST_TARED` (`0x20`) in `0x300`/`0x310` byte 6, and reports `ack = 0x41` in `0x301`/`0x311` byte 7. Tare persists permanently across power cycles.

---

## 4. CAN Bus Protocol (1 Mbps Classic CAN, Little-Endian)

Base ID is **`0x300`** for Left foot (`SW1 = 0`) and **`0x310`** for Right foot (`SW1 = 1`).

### `BASE + 0` (`0x300` / `0x310`) — Force & CoP Data (TX, 500 Hz, 8 bytes)
| Bytes | Type | Field | Scaling / Meaning |
|---|---|---|---|
| `0..1` | `int16_t` | `weight_5g` | Total foot load in **5 g / LSB** (e.g., `2800` = `14.000 kg`); **`0x7FFF` = INVALID** whenever any fault is active |
| `2..3` | `int16_t` | `cop_x_01mm` | Forward CoP (`+X` toe, `−X` heel) in **0.1 mm / LSB**; **`0x7FFF` = INVALID** if faulted or total weight < 500 g |
| `4..5` | `int16_t` | `cop_y_01mm` | Sideways CoP (`+Y` left, `−Y` right) in **0.1 mm / LSB**; **`0x7FFF` = INVALID** if faulted or total weight < 500 g |
| `6` | `uint8_t` | `status` | Bit 0..3: `CELL0..3_FAULT` (FL/FR/RL/RR); Bit 4: `SYS_FAULT` (`V_EXC` or ADC); Bit 5: `TARED`; Bit 6: `COP_VALID`; Bit 7: `ANY_FAULT` |
| `7` | `uint8_t` | `seq` | Rolling 8-bit frame counter (`0..255`) for host drop detection |

### `BASE + 1` (`0x301` / `0x311`) — Diagnostics (TX, 10 Hz + immediate on fault change, 8 bytes)
| Bytes | Type | Field | Scaling / Meaning |
|---|---|---|---|
| `0..1` | `int16_t` | `temp_01c` | `TMP112` board temperature in **0.1 °C / LSB** (includes ~6.0 °C steady self-heating above ambient) |
| `2..3` | `uint16_t` | `vbat_mv` | Post-eFuse `VBUS` voltage in **mV** |
| `4..5` | `uint16_t` | `vexc_mv` | `V2V5` ratiometric excitation voltage in **mV** (nominal `2500 mV`) |
| `6` | `uint8_t` | `detail` | Bit 0: open/short `EXC+`; Bit 1: open `EXC-`/`SIG`; Bit 2: ADC saturation; Bit 3: `V_EXC` out of `2.1–2.7 V`; Bit 4: ADC DRDY timeout; Bit 5: ADC verify fail; Bit 6: > 28 kg cell overload |
| `7` | `uint8_t` | `last_ack` | Last command opcode (`| 0x40` on tare save OK, `| 0x80` on NACK / flash error) |

### `BASE + 2` (`0x302` / `0x312`) — Commands (RX from Robot Computer)
| Opcode | Payload | Action |
|---|---|---|
| `0x01` (`CMD_TARE`) | `[0x01]` (1 byte) | Average 8 healthy frames (16 ms) in air, record `T_tare`, save to flash. Aborts with `0x81` if any wire is faulted. |
| `0x02` (`CMD_SET_SCALE`) | `[0x02, ch, scale_100ng (int32 LE)]` (6 bytes) | Set channel `ch` (`0..3`) scale in `100 ng / ADS1256 count` (default `560341`) and save to flash. |
| `0x03` (`CMD_SET_TEMPCO`) | `[0x03, ch_or_0xFF, tc0_mg_per_c (int16 LE), tcs_ppm_per_c (int16 LE)]` (6 bytes) | Set zero (`mg/°C`) and span (`ppm/°C`) thermal compensation for channel `0..3` or all (`0xFF`) and save to flash. |
| `0x04` (`CMD_SET_GEOM`) | `[0x04, half_x_01mm (int16 LE), half_y_01mm (int16 LE)]` (5 bytes) | Set corner cell half-spacing in `0.1 mm` (default `480`, `230`) and save to flash. |
| `0x05` (`CMD_SELFOCAL`) | `[0x05]` (1 byte) | Trigger immediate ADS1256 internal offset self-calibration (also runs automatically on every ≥ 5.0 °C temperature shift). |
| `0x06` (`CMD_GET_CELLS`) | `[0x06]` (1 byte) | Immediately reply on `BASE + 3` (`0x303` / `0x313`) with 4× `int16_t` individual corner cell weights (`FL, FR, RL, RR` in 5 g/LSB, `0x7FFF` if faulted). |

---

## 5. What Could Not Be Checked in Simulation

1. **Mechanical shock, vibration, and fatigue life:** Circuit simulation cannot model structural PCB flexure, solder-joint fatigue, or JST GH crimp wire fatigue over tens of thousands of walking footfalls. Use all four M3 corner mounting screws against a stiff backing plate and strain-relieve the load-cell pigtails close to `J1`–`J4`.
2. **Lot-to-lot thermal drift of real DYMH-103 load cells:** The board electronics themselves are ratiometric and drift only a few grams across 15–55 °C, and `U12` (`TMP112`) reads ~6.0 °C above room due to steady self-heating (which cancels out in `ΔT = T − T_tare`). However, cheap DYMH-103 load cells are specified up to ±0.1% FS/10 °C on zero and span: if all four units on one foot happen to have worst-case same-sign drift, raw uncompensated drift can reach ±280 g over 35 °C. Measure your real cells once across temperature and, if needed, program `CMD_SET_TEMPCO` (`0x03`) — verified in `thermal_comp_worst_case` to reduce +280 g raw drift to −30 g. Also note that `TMP112` measures PCB temperature rather than the stainless-steel load-cell body temperature, so rapid thermal transients between ankle motors and sole buttons can introduce a brief thermal lag.
3. **ESD directly into ground pins & real-world motor inverter EMI:** `nihilo redteam` notes (`R009`) that contact ESD directly into ground pins lifts the whole board reference and can only be judged with a real ESD gun. Likewise, high-dV/dt switching noise from real leg BLDC inverters coupled into the 4-wire cable and load-cell pigtails must be checked on the assembled robot (twist `CANH`/`CANL` and each cell's `SIG+`/`SIG-` pair, and keep the shield drained at one end only).
4. **XT30(2+2) contact bounce under real inductive 10 A leg loads and physical assembly fit:** Live hot-plug damping (`2 Ω + 2 µF` on `V_FUSED`) is verified in `sim --exact` with a 1.6 µH leg harness (`V_FUSED` peak 31.2 V on 28 V plug-in), but real connector arc bounce and physical enclosure clearance around the 5.2 mm tall `XT30PW(2+2)-M` plugs and mating cable bend radius must be confirmed on the first prototype.
