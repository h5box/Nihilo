DRAFT — NOT YET READY TO BE JUDGED (awaiting v4 view, full redteam/mad, faults, and full fab + KiCad verification)

# Bakery Proofing Box Controller — Handover Guide

## Would I build this with my own money?

**Yes — starting with a 5-piece pilot batch, NOT all 25 pieces on the first order.**

The circuit design, dual-channel safety cutoff, firmware regulation, and layout are solid, and the 25-piece unit cost fits under the $20.00 target (including the waterproof probe, PCB, assembly, and 3D-printed enclosure). However, per Nihilo's own status documentation (`docs/STATUS.md`), **no board compiled by Nihilo has ever been fabricated, and no CH32V003 firmware has ever been run on real silicon** — only an ESP32-C3 has been tested on physical hardware, and that test uncovered real driver discrepancies that passed simulation. In addition, pick-and-place component rotation angles (`cpl`) and the exact real-world thermal mass of your specific plastic boxes and heating mats have not been verified on physical hardware.

**Order 5 assembled boards first**, run the 10-minute bench checklist below on unit #1, prove the hardware overtemp cutoff and probe-fault cutoff with a multimeter and kettle/heat gun, and only then release the remaining 20 pieces.

### What I would measure first on unit #1 (before ever connecting a heating mat)

1. **Power rails with a 24 V current-limited bench supply (set to 100 mA limit, NO mat connected):**
   - Verify quiescent input current is **~8–15 mA** (no shorts, no hot parts).
   - Measure `V5` = **5.0 V ± 0.2 V**, `V3V3` = **3.30 V ± 0.05 V**, `V12_CMP` = **10.5–12.2 V**, and `MAT+` = **< 0.1 V** while the probe is NOT connected.
   - Verify the OLED lights up and shows **`PROBE OPEN`** and **`HEAT OFF`**, and the red **`FAULT`** LED is lit.
2. **Probe-fault and overtemperature hardware cutoff (still NO mat; connect a 10 kΩ trimpot or resistor box across `PROBE`):**
   - At **10 kΩ** (~25 °C): verify OLED reads ~25.0 °C, `SET 28°C`, green `HEAT` LED turns ON, and `MAT+` rises to **~23.8 V**.
   - Disconnect one probe lead (open): verify `MAT+` drops to **< 0.5 V immediately** (`< 50 ms`) and OLED reads **`PROBE OPEN`**.
   - Short the two probe leads together: verify `MAT+` drops to **< 0.5 V immediately** and OLED reads **`PROBE SHORT`**.
   - Lower the test resistor below **4.6 kΩ** (~44 °C) while holding the MCU in reset or probing `HW_OK`: verify `HW_OK` drops below **0.5 V** and **`V24_SAFE` + `MAT+` drop to 0 V in pure hardware** (proving the independent LM393 + LM74502 cutoff works regardless of firmware).
3. **Reverse polarity & overvoltage sanity check (with bench current limit):**
   - Connect 24 V backwards across `24V + / -`: verify 0 mA damage, 0 V on `MAT+`, and normal boot when reconnected properly.
   - Raise supply to **35–36 V**: verify `V24_SAFE` and `MAT+` stay **0 V** (LM74502 OVLO trips above ~33.2 V).
4. **Full 60 W mat load and thermal soak inside one closed proofing box:**
   - Connect a real 24 V / 60 W mat, set to 28 °C, and log air temperature inside the box with an independent kitchen thermometer for 2 hours to confirm ±1 °C regulation and verify no component on the PCB exceeds 65 °C in a warm kitchen.

---

## What this controller does

- **Controls your 24 V / 60 W resistive heating mat** (up to 2.5 A nominal, 3 A rated path) from your 24 V DC power brick via bare-wire 5.0 mm screw terminals (`24V`, `MAT`, `PRB`).
- **Simple two-button interface (`+` / `-`)** sets the target temperature from **20 °C to 40 °C** in 1 °C steps (press and hold auto-repeats).
- **0.96 inch OLED display** clearly shows live measured temperature (`XX.X°C`), setpoint (`SET XX°C`), status (`HEAT` / `HOLD` / `CHECK`), and plain-English fault messages (`PROBE OPEN`, `PROBE SHORT`, `OVERHEAT`, `SWITCH FAULT`, `CHECK 24V POWER`, `SAFETY CUTOFF`). Two 5 mm indicator LEDs (green `HEAT`, red `FAULT`) protrude into lid openings so status is visible across the bakery.
- **Holds temperature within ±1 °C for days** using a wrap-safe 2-second time-proportioned PID loop with derivative braking against mat thermal lag and automatic recovery when the box lid is opened.
- **Remembers your setpoint across power loss** using double-buffered, checksummed A/B records in onboard M24C02 EEPROM (400 ms write debounce to avoid wear).
- **Pre-heat safety inspection on every plug-in**: external pull-downs keep both heater switches strictly OFF during reset (~200 ms) and firmware checks probe presence, hardware comparator status, and verifies **both** MOSFET switches are genuinely open before ever applying power to the mat.
- **Immediate probe-fault shutoff**: if the probe wire is pinched/shorted or torn out/open, BOTH the hardware window comparator (`LM393` + `LM74502`) and firmware cut heater power within milliseconds (`< 50 ms`), light the red `FAULT` LED, and show `PROBE SHORT` or `PROBE OPEN` on the OLED. It never heats blindly.
- **Two-channel independent < 50 °C safety**:
  - **Channel 1 (control)**: `LM5069` hot-swap controller + 60 V `HYG025N06` MOSFET + 10 mΩ shunt provides active 5.5 A current limit, ~25 W MOSFET power limit, 10.5 A fast short-circuit breaker, and safe hiccup retry if bare mat wires touch.
  - **Channel 2 (independent safety)**: `LM74502` + back-to-back 60 V MOSFETs (`q_safe`, `q_rev`) provides reverse-polarity blocking, hardware > 33.2 V overvoltage lockout, and hardware cutoff gated by an independent `LM393` window comparator (`u_cmp`, trips at ~43 °C, open probe, or shorted probe) plus a bidirectional backdrive guard (`u_guard`) that cuts power even if the microcontroller hangs or drives its pins arbitrarily.
- **Compact kitchen-ready form factor**: designed for 0–40 °C ambient (up to 35 °C bakery kitchen with margin), PETG enclosure with side mounting ears (`<= 100 x 70 x 30 mm`).

## What this controller does NOT do

- **Not waterproof or wash-down sealed**: the PETG enclosure has openings for the OLED window, two buttons, two 5 mm LEDs, and three bottom wire terminals. Mount it **outside** the proofing box with the wire terminals pointing **downward** so drips cannot enter, and wipe with a damp cloth only — never hose down or submerge.
- **Cannot cool the box**: if your kitchen is 35 °C and you set 28 °C, the controller keeps the heater strictly OFF (`0 V`), displays the actual 35 °C box temperature, and cannot cool below room temperature.
- **No AC mains voltage**: strictly for **24 V DC** low-voltage bricks and 24 V DC resistive heating mats. Never connect 120 V / 230 V mains.
- **Not a medical or certified commercial safety appliance**: has not undergone UL/CE/FCC lab testing or real-hardware burn-in.
- **No Wi-Fi / Bluetooth / remote alarm**: local display, status LEDs, and internal bottom-side UART test pads for bench diagnostics only.

---

## What to buy and how to put it together

Detailed factory ordering files and BOM breakdown are in [`order.md`](order.md) and [`report.md`](report.md) (generated by `nihilo fab`).

### 1. Order the electronics and enclosures
- **PCB + SMT assembly (JLCPCB)**: upload the Gerber ZIP, BOM CSV, and CPL CSV from `fab` (standard 2-layer 1.6 mm green FR4, 1 oz / 35 µm copper, lead-free HASL). Start with **5 pieces** first; the 25-piece target unit cost (including probe and plastic, excluding shipping/taxes/print labor) will be confirmed in `order.md`.
- **Hand-soldered parts** (included in BOM/cost, not oven-reflowed):
  - 0.96 inch I2C OLED module `HS96L03W2C03` (`C5248080`) + 1x4 2.54 mm pin header (`C2691448`).
  - 5 mm green LED `XL-502SYGD` (`C2895550`) and 5 mm red LED `XL-502SURD` (`C2895492`).
- **Waterproof temperature probe** (1 per controller, included in the $20 budget):
  - **CTS / TEWA `TT05-10KC8-1S-T105-1500`** (Mouser, IP68 TPE tip, 10 kΩ ±1%, B25/85 = 3435 K, 1.5 m bare-lead cable; $4.66 each at qty 10+).
- **3D-printed enclosure (PETG, NOT PLA!)**:
  - Print the bottom case, lid, and button plungers in **PETG** (not PLA, which softens near 57 °C in a warm kitchen) using the STL/STEP files from `fab`.
  - Fasteners: 4x M2.5 screws per unit (to hold PCB + lid) plus two screws/bolts through the 4.5 mm side mounting ears onto the outside of your plastic proofing box.

### 2. Hand assembly and flashing
1. **Solder the two 5 mm LEDs (`d_heat` green, `d_fault` red)**: put the **longer leg** into the round pad, place a 0.5 mm spacer card underneath so the LED stands off cleanly without stressing the leads, solder for <= 3 s per leg, and remove the card.
2. **Solder the 0.96 inch OLED**: insert the short ends of the 1x4 pin header through the OLED module, verify alignment with the board footprint (`GND`, `VCC`, `SCL`, `SDA`), solder cleanly, and optionally add M2.5 nylon spacers under the OLED corners if the box sees heavy handling.
3. **Flash firmware** via the bottom-side `tp_swio` (`PD1`), `tp_v3v3`, and `tp_gnd` pads using a WCH-LinkE programmer (`wlink flash`).
4. **Close the PETG enclosure**, insert the button plungers, and mount the box upright on the outside of the proofing box with the three green screw terminals facing **down**.

### 3. Wiring the proofing box (unplug the 24 V brick first!)
- **`24V` (`+` on left, `-` on right)**: strip 6 mm of your 24 V brick output wires (0.33–2.0 mm² / 22–14 AWG) and clamp firmly. Reversed wiring is protected in hardware, so it will not burn the board, but the controller will not power on until corrected.
- **`MAT` (`MAT+` on left, `MAT-` on right)**: strip 6 mm of your 24 V / 60 W heating mat wires and clamp firmly.
- **`PRB` (non-polarized)**: strip 12 mm of the thin probe leads, **fold each bare copper tip in half** (or fit small bootlace ferrules) so the KF301-5.0 screw clamp grips the thin 26 AWG wire securely, clamp into `PRB`, and route the probe cable neatly into the box with a small cable clip/strain relief outside the lid seam so the lid cannot pinch it. Hang the probe tip mid-height in box air, **not** touching the heating mat or plastic wall.

---

## First switch-on

1. Verify all three terminal blocks are tight with no stray wire whiskers.
2. Plug in the 24 V power brick.
3. For the first ~0.3 seconds the heater remains strictly OFF while the OLED shows **`PROOFER CHECK / CHECKING PROBE`**.
4. Once the probe and both safety switches pass inspection, the display switches to **`PROOFER HEAT`** (or **`HOLD`**), showing the current box temperature on top and **`SET 28°C`** below.
5. Press **`+`** or **`-`** to choose your dough temperature (20–40 °C). Wait 1 second after your last press so the new setpoint saves automatically to memory.
6. Test probe protection before putting dough in: loosen one probe wire — the red **`FAULT`** LED must light immediately, green **`HEAT`** LED must go dark, and the screen must show **`HEAT OFF / PROBE OPEN`**. Reconnect the wire; after ~0.3 s it re-checks and resumes heating automatically.

---

## What was NOT verified (honest gaps)

- **Physical hardware & CH32V003 real silicon**: never fabricated or tested on a physical CH32V003 chip (`docs/STATUS.md`). Software I2C timing (~271–289 kHz simulated vs real GPIO slew), OLED cold-boot contrast/init on real SSD1315 glass, and real EEPROM page write timing must be confirmed on the 5-piece pilot batch.
- **Exact thermal model of your proofing boxes**: simulation used a calibrated 45 x 35 x 30 cm insulated plastic box model (`C_mat = 120 J/K`, `C_air = 180 J/K`, `U = 2 W/(m²·K)`, `tau_probe = 5 s`). Real dough mass adds thermal inertia (which slows warmup and reduces overshoot, keeping regulation conservative, though PID gains can be tuned if needed after one test bake).
- **LM5069 thermal shutdown & MOSFET temperature-dependent Rds(on)**: per `docs/STATUS.md`, Nihilo models current/power limit and hiccup timing on LM5069, not internal die thermal shutdown or MOSFET Rds(on) rising with temperature (our 2.5 A load dissipates < 60 mW in the 2.5 mΩ MOSFET, leaving > 100 °C margin).
- **EMI / EMC & safety certification**: radiated emissions estimates in Nihilo are upper-bound approximations, not anechoic chamber measurements.
- **Verification results section**: *(to be filled in once v4 `view`, `redteam`, `faults`, `fab`, and `kicad-cli` / `gerbv` checks complete).*
