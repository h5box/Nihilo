# SN74LVC1G00
- Genuine TI datasheet `SCES212AC` (Apr 1999, rev Aug 2026); p. 19 Package Option Addendum (7-Oct-2025) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.A`/`.B`/`E4`/`G4` omitted; other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YZP` omitted).
- Output `Y` abs max (p. 4): `-0.5 V` to `6.5 V` in high-Z or power-off state; `-0.5 V` to `VCC + 0.5 V` in high or low state. Recommended `VO` is `0` to `VCC` (p. 5).
- Input/output clamp current `IIK`/`IOK` (`VI`/`VO < 0`): `-50 mA` (p. 4). Abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (p. 4); `max` row uses recommended 24 mA at 3 V (p. 5). Storage temp `-65..150 C` (p. 4). ESD CDM `1000 V` (p. 4). Data retention `VCC` min `1.5 V` (p. 5).
- Thermal (DBV, p. 5): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `output_high` (`IOH`=-100 uA) is printed `VCC - 0.1 V`, entered as `-0.1 V` with `; below vcc` (p. 6). `VOH`/`VOL` values match for both `-40..85 C` and `-40..125 C`.
- Switching `tpd` in `values.csv` is from Section 5.6 (p. 6, first table, `CL=15 pF`, `-40..85 C`). For `CL=30/50 pF` (p. 6 Sec 5.7, `-40..85 C`): 1.8V 3.1..9, 2.5V 1.3..5.5, 3.3V 1..4.7, 5V 1..4 ns; Sec 5.8 (p. 7, `-40..125 C`): 1.8V 3.1..9.7, 2.5V 1.3..5.8, 3.3V 1..5, 5V 1..4.3 ns.
- `Cpd` (p. 7, `f=10 MHz`, `TA=25 C`): 22 pF (1.8V/2.5V), 23 pF (3.3V), 25 pF (5V). `Δt/Δv` max (p. 5): 20 ns/V (1.8/2.5V), 10 ns/V (3.3V), 5 ns/V (5V).
- `case.csv` note: `land_outer` and `land_inner` not drawn on p. 41.
