Edition is DS41976 Rev. 5 - 2, December 2024 (LCSC C2071691); `revision` recorded as `5 - 2` per forms.md §2.
`AP64351SP-13` does not appear in this datasheet at all (p23 Ordering Information lists only `AP64350SP-13`), so `AP64351SP-13` has `-` in all trailing cells of `source.csv` per §2.
`source.csv` `ambient` = `-40C..85C` (p4 TA, since p23 has no Op Temp column); `packing` = `reel 4000` (p23).
`pins.csv` pad 4 is `RT/CLK` (`analog`), not `SS`; AP64350 has internal soft-start (2 ms, p5) and no `SS` pin (`softstart_current=-`, no `limits.csv absolute SS`).
`frequency`: p5 `fsw` is 450/500/550 kHz at `RT = 200 kΩ (±1%)`; `RT/CLK` cannot be left floating (p13).
`limits.csv absolute`: transient ratings VIN +45.0 V (400 ms) and SW -2.5 V to VIN + 2.0 V (20 ns) excluded per §4; BST is VSW-0.3 to VSW+6.0 V, SW DC is -0.3 to VIN+0.3 V.
`values.csv`: `power_gm` left `-` (p18 gives transresistance RT = 0.089 V/A, not A/V); `enable_rise`/`enable_fall` used per §9 (p5 thresholds); `lockout_fall=3.1 V` from p11 §5 (Eq 3 notes VOFF > 3.3 V for divider programming).
`case.csv` (SO-8EP, p24): leads sit at top/bottom rows, so across=vertical (`E=3.80/3.85/3.90`, bottom `E0=3.85/3.90/3.95`; `H=2.11/2.41/2.71` `below_across`; `Y1=2.613` `land_below_across`) and along=horizontal (`F=2.75/3.05/3.35` `below_along`; `X1=3.502` `land_below_along`); `X2=4.612` is horizontal span of 4 pads.
`inductor`/`output_capacitor`: p13 Table 1 `3.3 V` row (`L=4.7 uH`, `C2=2 x 22 uF = 44 uF`, `C1=10 uF`, `C3=100 nF`).
