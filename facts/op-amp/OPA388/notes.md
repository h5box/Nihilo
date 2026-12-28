`limits.csv`: AMR (p6) gives supply `VS = (V+) - (V-)` max 6 V (single) / ±3 V (dual), written on `V+`; input common-mode is `(V-) - 0.5 V` to `(V+) + 0.5 V` (high end in `over-supply`, `counts_from=V+`; differential max is `(V+) - (V-) + 0.2 V`; input current max ±10 mA). `Output short circuit` is `Continuous` (no numeric `amps`).
`ambient` uses Recommended Operating Conditions `-40..125 °C` (p6 Sec 6.3); AMR `Operating, TA` is `-55..150 °C` (p6 Sec 6.1).
`gain` (p9, `R_LOAD = 10 kΩ`): `least` 120 dB from -40..125°C line (25°C min is 126 dB), `typical` 148 dB at 25°C; `R_LOAD = 2 kΩ` lines also listed (126/148 dB at 25°C, 120/148 dB over temp for OPA388/OPA2388).
`swing_low`/`swing_high` at `rl=10kohm`: `most` 25 mV from `-40..125°C, both rails` line (25°C max is 20 mV for both rails).
`short_source`/`short_sink`: first line `VS = 5.5 V` (±60 mA); `VS = 2.5 V` is ±30 mA (p9).
`supply_current`: first line `VS = ±1.25 V (2.5 V)` gives 1.7 / 2.4 mA; `VS = ±2.75 V (5.5 V)` gives 1.9 / 2.6 mA (p9).
`load_capacitance` is `-` because EC table references only Fig 6-26 curve (p15), with no numeric cap limit.
`source.csv` omits `.B` and `G4` plating suffixes on p29 (`OPA388IDBVR.B`, `OPA388IDBVT.B`, `OPA388IDBVTG4`, `OPA388IDBVTG4.B`) and non-SOT-23-5 packages (SOIC/VSSOP/TSSOP, OPA2388/OPA4388).
Typo in Sec 6.4 Thermal Information (p6): `DGK (VSSOP)` column header says `5 PINS` instead of `8 PINS` (Fig 5-2 on p4 shows 8 pins); `DBV (SOT-23)` is unaffected.
Datasheet prints `+IN`/`-IN` (p4); written `INP`/`INN` to preserve `over-supply`+`counts_from` because `facts.py:295` `.strip("-")` turns `-IN` and `IN-` into `IN`.
