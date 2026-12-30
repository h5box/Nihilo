`enable_fall` and `enable_rise` both use `VEN_TH` (1.05/1.20/1.38 V, p5): Section 6.3.6 (p11–12) confirms the same 1.2 V threshold disables the device (hysteresis is current-based via `IEN_HYS = -3.6 µA`, not voltage); p16 notes `VEN < 1.0 V` for shutdown mode.
`case.csv` (`DDA0008B` 4214849/B 09/2025): p31 Bottom View exposed thermal pad 9 is `2.11–2.71 mm` (`below_across`) × `2.8–3.4 mm` (`below_along`).
p32 land pattern: `land_centres` `5.4 mm`, `land_length` `1.55 mm`, `land_width` `0.6 mm`, `land_pitch` `1.27 mm`; `land_below_across` `2.95 mm` and `land_below_along` `4.9 mm` are the copper pad (`NOTE 9`), not the `2.71 × 3.4 mm` solder mask opening.
`limits.csv`: `BOOT` has both `absolute` (-0.3 V to 49 V to GND) and `over-supply` (`5.5V` counted from `SW`, p4); `ambient` `-40C..125C` is from p25 Package Option Addendum `Op temp` (Section 5.3 lists `TJ`).
`feedback_voltage` combines widest range for least/most (`0.735–0.765 V`, -40 to 125 °C) and 25 °C for typical (`0.750 V`, p5); `frequency_range` uses RT mode (200–2500 kHz; SYNC mode is 250–2300 kHz, p4).
`enable_current` is `4.6 uA` (`-4.6 µA` typ at `Enable threshold +50 mV`, p5; `-1.0 µA` at `-50 mV`).
`inductor` `6.5 uH` (p18), `output_capacitor` `94 uF` (2×47 µF, p19; calculated min for that example is 75.6 µF), and `input_capacitor` `4.4 uF` (2×2.2 µF, p20; text also recommends 4.7–10 µF plus 0.1 µF HF bypass) are from the 5 V Section 7.2 design; p7/p21 curves list `L = 5.6 µH`.
`overload` is `foldback` (frequency divided by 2/4/8 at 75%/50%/25% of VREF, p15); `esd-hbm` is `2kV` (CDM is `0.5 kV`, p4).
`source.csv` omits `.A`, `G4`, and `G4.A` plating variants from p25.
