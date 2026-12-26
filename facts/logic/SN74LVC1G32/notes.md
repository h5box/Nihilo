# SN74LVC1G32
- Genuine TI datasheet `SCES219W` (Apr 1999, rev Aug 2026); p. 20 Package Option Addendum (5-Nov-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.A`/`.B`/`E4`/`G4` and other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YZP` omitted).
- Output `Y` abs max (p. 5): `-0.5..6.5 V` high-Z/power-off, `-0.5..VCC+0.5 V` high/low state. Recommended `VO`: `0..VCC` (p. 6).
- Clamp current `IIK`/`IOK`: `-50 mA`; abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (`max` row uses 24 mA at 3 V, p. 6); storage `-65..150 C`, ESD CDM `±1000 V` (p. 5). Data retention `VCC` min `1.5 V` (p. 6).
- Thermal (DBV, p. 6): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `VOL` and `Ioff` differ by temp range (p. 7); `values.csv` takes recommended `-40..125 C` (`-40..85 C` values: `VOL` 0.3/0.4/0.55/0.55 V at 8/16/24/32 mA, `Ioff` ±10 uA).
- Switching `tpd` in `values.csv` is Sec 5.6 (p. 7, `CL=15 pF`, `-40..85 C`). For `CL=30/50 pF` (Sec 5.7–5.8, pp. 7–8): `-40..85 C` 1.8V 2.8..8, 2.5V 1.2..5.5, 3.3V 1.1..4.5, 5V 1..4 ns; `-40..125 C` 1.8V 2.8..9, 2.5V 1.2..6, 3.3V 1..4 (printed lower than 4.5 ns), 5V 1..4.5 ns.
- `Cpd` (p. 8, `f=10 MHz`, `TA=25 C`): 20/20/21/22 pF at 1.8/2.5/3.3/5 V. `case.csv`: `land_outer`/`land_inner` not drawn (p. 29).
