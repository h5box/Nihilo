`theta-ja` is `55C/W` (MAX) from Section 5.2 Thermal Information (p3, 1-in² 2-oz Cu), stopping at the thermal data table per forms.md rule 1.3; p1 AMR footnote (1) prints `Typical RθJA = 45°C/W` on the same 1-in² 2-oz Cu board (matching `PD = 2.8 W`), and p4 shows `160°C/W` max on minimum pad area.
`case_amps` is `182 A` (silicon limit, TC = 25 °C) and `case_amps_package` is `60 A` (package limit), both from p1 AMR; Figure 12 (p6) caps DC current at 60 A.
`amps` (`27 A`) and `watts` (`2.8 W`) are at TA = 25 °C on 1-in² 2-oz Cu (p1 AMR); p1 also lists `PD = 108 W` at TC = 25 °C.
`on_ohms_hot` is `-` because Section 5.1 (p3) has no row above 100 °C (only normalized curve Fig. 8, p6); `EAS = 115 mJ` single pulse (ID = 48 A, L = 0.1 mH, RG = 25 Ω, p1).
`source.csv`: p11 Package Option Addendum lists Op temp `-` for `CSD17575Q3` and `-55 to 150` °C for `CSD17575Q3T`; `.B` plating variants omitted.
`pins.csv`: pads 5–8 and `EP` are all drain (`D`), matching p1 Top View and p8 Bottom View (9 pads total in `case.csv`).
`case.csv`: p9 Recommended PCB Pattern is rotated 90° vs p8 Top View; `land_below_across` `1.900 mm` is the main drain pad height (plus `0.410 mm` notched finger zone; `0.630 + 0.560 + 1.900 + 0.410 = 3.500 mm`).
`land_below_along` is `-` because p9 only prints half-width `1.225 mm` from edge of pad 8 to centerline, not the full drain pad width.
`gate_diode` is `no`: p1 symbol shows no gate clamp diode and p7 only carries standard ESD handling text.
