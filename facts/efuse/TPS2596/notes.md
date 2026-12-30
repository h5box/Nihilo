Pin 8 differs between variants: `OVCSEL` (`analog`, clamp select) on TPS259621DDAR and `OVLO` (`input`, divider threshold) on TPS259631DDAR (p4).
Package Option Addendum (p39) is dated 10-Nov-2025; `.A` plating duplicates are omitted. `Op temp` on p39 is -40..125 C, while p1/p5 specify -40..125 C as junction temperature `TJ`.
Table 7.1 (p5) lists `IN` max 21 V continuous (22 V at `TA=25 C`), `OUT` max `min(21, VIN+0.3)`, `TJ` internally limited, and no `ILM` voltage rating. Table 7.3 (p5) lists `dVdt` capacitor voltage rating min 4 V and `RILM` 453..7869 ohm.
Thermal Information (p6) gives `RthetaJA = 52.7 C/W` with EP soldered (119.8 C/W without EP) and `PsiJT`/`PsiJB` only (no `RthetaJB` or `RthetaJC`).
`shutdown_current` uses the `VIN >= 4 V` row (0.4 uA typ, 1.132 uA max, matching default `VIN = 12 V` and Fig. 6 p10); `VIN < 4 V` is max 0.1 uA (no typ). Disabled current with `VSD < VEN < VUVLO(F)` is ~50 uA (Fig. 5 p10).
`fast_trip = 1.5 x` (Sec. 8.3.3.3 p23) and `fast_delay = 5 us` (`tSC`, Table 7.6 p8) describe the fast short-circuit current clamping circuit, which regulates down to `ILIM` without turning the FET completely off.
`limit_constant` is `-` because Eq. 5 (`RILM = 903 / (ILIM - 0.0112)`, p22) has a 0.0112 A offset and is not pure `I = K / R`.
`on_ohms` uses `VIN > 4 V` (typ 89 mohm at 25 C, max 131 mohm over -40..125 C); `VIN < 4 V` is typ 97 mohm / max 143.4 mohm (p7).
`slope_open` uses the first printed `CdVdt=Open` row (`VIN=2.7 V`: 28.9 V/ms; `5 V`: 42.7, `12 V`: 75.1 V/ms, p8). `monitor_gain` uses first row `IOUT=0.13 A` (`2 A`: 635.77/657.15/684.05 uA/A, p6).
`land_below_across`/`land_below_along` (p46) are the full copper pad `2.95 x 4.90 mm` (`solder mask over copper`); the inner SMD mask opening is `2.40 x 3.10 mm`.
