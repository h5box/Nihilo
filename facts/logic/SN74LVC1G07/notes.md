# SN74LVC1G07
- Genuine TI datasheet `SCES296AG` (Feb 2000, rev Oct 2025); p. 14 Package Option Addendum (29-Nov-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.A`/`.B`/`E4`/`G4` omitted; other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YZP`, `YZV` omitted).
- Input/output clamp current `IIK`/`IOK` (`VI`/`VO < 0`): `-50 mA` (p. 4). Abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (p. 4); `max` row uses recommended 24 mA at 3 V (p. 5). Storage temp `-65..150 C` (p. 4). ESD CDM `1000 V` (p. 4), MM `200 V` (p. 1). Data retention `VCC` min `1.5 V` (p. 5).
- Thermal (DBV, p. 5): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `Co` (output capacitance, p. 6): 5 pF typ (`VCC=3.3 V`, `VO=VCC or GND`). `Cpd` (p. 6, `f=10 MHz`, `TA=25 C`): 3 pF (1.8/2.5 V), 4 pF (3.3 V), 6 pF (5 V).
- Switching `tpd` in `values.csv` is from Section 5.6 (p. 6, first table, `-40..85 C`; load per Fig. 6-1, p. 8). Section 5.7 (p. 6, `-40..125 C` recommended): 1.8V 2.4..8.6, 2.5V 1..6, 3.3V 1.5..4.7, 5V 1..4 ns.
- `Δt/Δv` max (p. 5): 20 ns/V (1.8/2.5 V), 10 ns/V (3.3 V), 5 ns/V (5 V). Operating `TA` is `-40..85 C` for DSBGA, `-40..125 C` for all other packages (p. 5).
- `case.csv` note: `land_outer` and `land_inner` not drawn on p. 34.
