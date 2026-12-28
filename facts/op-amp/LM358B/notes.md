TI SLOS068AB (Rev. AB, October 2024; Package Option Addendum dated 22-Dec-2026) covers LM158/LM258/LM2904/LM358 families; only target LM358BIDR and LM358BAIDR in SOIC (D) are entered (omitting `.A`/`.B`/`G4` duplicates, non-D packages, and other device families).
`differs` for `LM358BAIDR` is `offset=2mV` (25 °C max ±2.0 mV vs ±3.0 mV for `LM358BIDR`; over -40..85 °C: ±2.5 mV vs ±4 mV). The EC table (p. 6) leaves TYP blank on the LM358BA row, though p. 1 broadly mentions 300 µV typical.
Pin 4 is named `V-` (p. 3), so its kind is `power-in`. `VS = (V+) - (V-)` limits are placed on `V+`: abs max 40 V (±20 V split), operating 3–36 V.
Abs max `amps` is `-` (only short-circuit duration "Unlimited" to GND at TA≤25 °C, VS≤15 V; short to VS can damage the device). `differential input voltage` is ±32 V (lower than the 40 V supply rating).
`common_high` uses `-2 V` (`V+ - 2 V`, recommended operating conditions p. 5 and full temp EC row p. 6); at 25 °C for VS=3..36 V it is `V+ - 1.5 V`.
`gain` combines full-temp MIN (`35 V/mV` = `35000 V/V`) with 25 °C TYP (`140 V/mV` = `140000 V/V`); 25 °C MIN is `70 V/mV` (`70000 V/V`), at VS=15 V, RL≥10 kΩ to V-.
`swing_high` has no RL-specified rows, so first row (`IOUT=50 µA`: 1.35/1.42 V) is entered; other rows are `IOUT=1 mA` (1.4/1.48 V) and `5 mA` (1.5/1.61 V). `swing_low` includes `rl=-` (`IOUT=50 µA`: 100/150 mV) and `rl=..10kohm` (VS=5 V, -40..85 °C: 5/20 mV); `IOUT=1 mA` row is 0.75/1 V.
`supply_current` uses the first printed row (`VS=5 V`: 300/460 µA per amplifier, -40..85 °C); at `VS=36 V`, max is `800 µA` per amplifier (p. 7).
Thermal info (p. 5, D SOIC-8): `RθJA=124.7 °C/W`, `RθJB=67.9 °C/W` (not `ψJB=67.2`), `RθJC(bot)` is `—`. ESD ratings (p. 4): HBM ±2000 V, CDM ±1500 V.
Package outline `D0008A` (4214825/C, p. 54) lists controlling dimensions in inches with metric equivalents in brackets (metric used verbatim); land pattern on p. 55 has no explicit `land_outer` or `land_inner`.
