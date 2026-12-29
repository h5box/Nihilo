Supports 1–2 cell Li-Ion/Li-Poly/LiFePO4 (3.50–8.40 V) and 1–6 cell NiMH; `VSET` resistor sets cell count and voltage (Table 7-2, p.18).
`CHM_TMR` resistor selects chemistry and safety timer: 5 h, 10 h, or disabled for Li+, and 4–22 h for NiMH (Table 7-1, p.17); Table 6.6 (p.8) gives the 10 h accuracy line.
Contradiction: Section 7.4.4 (p.24) prints non-recoverable fault status as STAT1 = LOW, STAT2 = HIGH, whereas Table 7-4 (p.22) and Fig. 7-2 (p.16) show STAT1 = LOW, STAT2 = LOW.
`RθJA` has two rows on p.5: JEDEC 60.3 °C/W (entered) and EVM 37 °C/W (1 oz Cu, 2-layer board).
`ambient` is from Package Option Addendum p.34 (−40 to 125 °C); Recommended Operating Conditions (p.4) and EC (p.6–8) specify junction temperature TJ only.
`slow_threshold` and `again_threshold` use Li-Ion `VBAT_LOWV` (2.7–3.0 V/cell) and `VRECHG` (75–125 mV below `VREG_ACC`); LiFePO4 uses 1.9–2.1 V and 175–225 mV, `VBAT_SHORT` is 2.2 V (Li-Ion) / 1.2 V (LiFePO4), and NiMH 2-cell `VRECHG` is 1.305–1.355 V/cell (p.7).
`battery_drain` uses OUT = 4.2 V (0.350 µA typ at 25 °C, 0.8 µA max at TJ < 105 °C); OUT = 8.4 V is 0.8 µA typ / 1.5 µA max (p.6). `standby_current` is 190 µA typ at IN = 5 V (230 µA at IN = 14 V, p.6).
`BQ25171QWDRCRQ1.A` on p.34 is omitted as the `.A` duplicate of `BQ25171QWDRCRQ1`.
Exposed thermal pad (pad 11, DRC0010U p.38–39) has two 0.25 mm anchor tabs at top and bottom (0.5 mm pitch) extending overall length to 3.4 mm, plus four optional Ø0.2 mm vias (X = ±0.575 mm, Y = ±0.95 mm).
`V_DO` (425 mV typ at VOUT = 4.35 V, IOUT = 500 mA, p.6) is left as `-` in `dropout` because `pass_ohms` (`R_ON`, p.7) is printed (`forms.md`: "if that is printed instead").
