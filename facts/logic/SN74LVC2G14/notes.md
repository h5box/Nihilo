# SN74LVC2G14
- Genuine TI datasheet `SCES200P` (Apr 1999, rev Nov 2026); p. 18 Package Option Addendum (30-Nov-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV) | 6` (lead-finish `.B`/`E4`/`G4` and other packages `DCK`, `YZP` omitted).
- Datasheet typos on p. 3: Fig. 4-1 caption says "5-Pin SC70, SOT-23" (6 pins drawn), and Table 4-1 swaps the text descriptions of pin 2 (`GND`, type `G`) and pin 3 (`2A`, type `I`). `pins.csv` follows Fig. 4-1 and pin types.
- Output `1Y`/`2Y` abs max (p. 4): `-0.5..6.5 V` high-Z/power-off, `-0.5..VCC+0.5 V` high/low state. Recommended `VO`: `0..VCC` (p. 4).
- Clamp current `IIK`/`IOK`: `-50 mA`; abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (`max` uses 24 mA at 3 V, p. 4); storage `-65..150 C`, ESD CDM `±1000 V` (p. 4). Data retention `VCC` min `1.5 V` (p. 4).
- Thermal (DBV, p. 5): `RθJA` 225.5, `RθJC(top)` 155.0, `RθJB` 138.2, `ψJT` 84.2, `ψJB` 137.9 C/W.
- Hysteresis `ΔVT` (p. 5): 0.3..0.8 (1.65V), 0.4..0.9 (2.3V), 0.4..1.1 (3V), 0.6..1.3 (4.5V), 0.7..1.4 V (5.5V). `VOH`/`VOL` at 100 uA printed `1.65V to 4.5V` (p. 5).
- Switching `tpd` in `values.csv` uses Sec 5.7 (p. 7, `-40..125 C`, widest temp range per rule 6c; load per Fig. 6-1, p. 8). Sec 5.6 (`-40..85 C`, p. 7): 1.8V 3.9..9.5, 2.5V 1.9..5.7, 3.3V 2..5.4, 5V 1.5..4.3 ns.
- `Cpd` (p. 7, `f=10 MHz`, `TA=25 C`): 16/17/18/21 pF at 1.8/2.5/3.3/5 V. `case.csv`: `land_outer`/`land_inner` not drawn (p. 25).
