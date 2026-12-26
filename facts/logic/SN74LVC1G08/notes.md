# SN74LVC1G08
- Genuine TI datasheet `SCES217AA` (Apr 1999, rev Aug 2026); p. 19 Package Option Addendum (22-Dec-2026) lists `DBVR` and `DBVT` in `SOT-23 (DBV)` (lead-finish `.A`/`.B`/`E4`/`G4` omitted; other packages `DCK`, `DPW`, `DRL`, `DRY`, `DSF`, `YZP` omitted).
- Output `Y` abs max (p. 4): `-0.5 V` to `6.5 V` in high-Z or power-off state; `-0.5 V` to `VCC + 0.5 V` in high or low state. Recommended `VO` is `0` to `VCC` (p. 5).
- Clamp current `IIK`/`IOK`: `-50 mA` (p. 4). Abs max `IO` ±50 mA, `VCC`/`GND` ±100 mA (p. 4); `max` row uses recommended 24 mA at 3 V (p. 5). Storage `-65..150 C`, ESD CDM `1000 V` (p. 4). Data retention `VCC` min `1.5 V` (p. 5).
- Thermal (DBV, p. 5): `RθJA` 357.1, `RθJC(top)` 263.7, `RθJB` 264.4, `ψJT` 195.6, `ψJB` 262.2 C/W.
- `output_high` (`IOH`=-100 uA) is `VCC - 0.1 V` for `-40..85 C` and `VCC - 0.15 V` for recommended `-40..125 C` (p. 6); entered `-0.15 V` with `; below vcc`.
- Switching `tpd` in `values.csv` is Sec 5.6 (p. 6, `CL=15 pF`, `-40..85 C`). For `CL=30/50 pF` (Sec 5.7–5.8, pp. 6–7): `-40..85 C` 1.8V 2.4..8, 2.5V 1.1..5.5, 3.3V 1..4.5, 5V 1..4 ns; `-40..125 C` 1.8V 2.4..10, 2.5V 1.1..7, 3.3V 1..6, 5V 1..5 ns.
- `Cpd` (p. 7, `f=10 MHz`, `TA=25 C`): 21 pF (1.8 V), 24 pF (2.5 V), 26 pF (3.3 V), 31 pF (5 V). `Δt/Δv` max (p. 5): 20 ns/V (1.8/2.5 V), 10 ns/V (3.3 V), 5 ns/V (5 V).
- `case.csv` note: `land_outer` and `land_inner` not drawn on p. 41.
