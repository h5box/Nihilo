# SN74LVC1G125
- Genuine TI datasheet `SCES223U` (Apr 1999, rev Aug 2026); p. 19 Package Option Addendum (28-Sep-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.B`/`E4`/`G4` and other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YZP` omitted).
- Pin 1 is active-low `OE` (overbar stripped per `forms.md`). Output `Y` abs max (p. 4): `-0.5..6.5 V` in high-Z/power-off, `-0.5..VCC+0.5 V` in high/low state. Recommended `VO`: `0..VCC` (p. 5).
- Clamp current `IIK`/`IOK`: `-50 mA`; abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (`max` row uses 24 mA at 3 V, p. 5); storage `-65..150 C`, ESD CDM `1000 V` (p. 4). Data retention `VCC` min `1.5 V` (p. 5).
- Thermal (DBV, p. 5): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `VOH`/`VOL` (p. 6) also have a 1.8 V / 8 mA row only for `-40..85 C` (`VOH` 1.4 V, `VOL` 0.45 V), omitted from `values.csv`. `IOZ` max 10 uA at `VCC=3.6 V`, `VO=0..5.5 V` (p. 6).
- Switching `tpd` in `values.csv` is Sec 5.6 (p. 6, `CL=15 pF`, `-40..85 C`). For `CL=30/50 pF`: Sec 5.7 (`-40..85 C`, p. 6) `tpd` 2.8..9 / 1.2..5.5 / 1..4.5 / 1..4 ns; `ten` 3.3..10.1 / 1.5..6.6 / 1..5.3 / 1..5 ns; `tdis` 1.3..9.2 / 1..5 / 1..5 / 1..4.2 ns. Sec 5.8 (`-40..125 C`, p. 7) `tpd` 2.8..9.3 / 1.2..5.8 / 1..4.7 / 1..4.2 ns; `ten` 3.3..10.4 / 1.5..6.9 / 1..5.6 / 1..5.2 ns; `tdis` 1.3..9.3 / 1..5.2 / 1..5.2 / 1..4.4 ns.
- `Cpd` (p. 7, `f=10 MHz`, `TA=25 C`): enabled 18/18/19/21 pF, disabled 2/2/2/4 pF at 1.8/2.5/3.3/5 V. `case.csv`: `land_outer`/`land_inner` not drawn (p. 27).
