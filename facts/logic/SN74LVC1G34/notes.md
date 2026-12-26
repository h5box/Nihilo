# SN74LVC1G34
- Genuine TI datasheet `SCES519O` (Dec 2003, rev Oct 2025); p. 19 Package Option Addendum (10-Dec-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.A`/`.B`/`E4`/`G4` omitted; other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YFP`, `YZP`, `YZV` omitted).
- Output `Y` abs max (p. 4): `-0.5..6.5 V` high-Z/power-off, `-0.5..VCC+0.5 V` high/low state. Recommended `VO`: `0..VCC` (p. 5).
- Clamp current `IIK`/`IOK`: `-50 mA`; abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (`max` row uses 24 mA at 3 V, p. 5); storage `-65..150 C`, ESD CDM `±1 kV`, HBM `±2 kV` (p. 4), MM `200 V` (p. 1). Data retention `VCC` min `1.5 V` (p. 5).
- Thermal (DBV, p. 5): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `II` and `ICC` differ by temp range (p. 6); `values.csv` takes `-40..125 C` (`II` ±2 uA, `ICC` 10 uA; `-40..85 C` values are `II` ±1 uA, `ICC` 1 uA).
- Switching `tpd` in `values.csv` is Sec 5.6 (p. 7, `CL=15 pF`, `-40..85 C`). For `CL=30/50 pF` (p. 7): Sec 5.7 (`-40..85 C`) 3.2..8.6 / 1.5..4.4 / 1.5..4.1 / 1..3.2 ns; Sec 5.8 (`-40..125 C`) 3.2..9.5 / 1.5..5.1 / 1.5..4.7 / 1..3.9 ns.
- `Cpd` (p. 7, `f=10 MHz`, `TA=25 C`): 16/16/16/18 pF at 1.8/2.5/3.3/5 V. `Δt/Δv` max (p. 5): 20 (1.8/2.5 V), 10 (3.3/5 V) ns/V. `case.csv`: `land_outer`/`land_inner` not drawn (p. 28).
