Official Bourns datasheet `REV. 05/23`, 5 pages (p5 is legal disclaimer `C1753 05/17/18R`; no document number printed on p1-4).
`source.csv` includes `CSS2H-2512R-1L00F` and the three other numbers printed in full (`CSS2H-2512C-000` jumper `<0.1mohm / 100A`, `CSS2H-2512K-4L00F`, `CSS2H-2512K-5L00F`); `x` rows follow the How to Order key (F=±1%, J=±5%, blank=13" reel 3000 pcs, E=7" reel 1000 pcs).
`drift` is -75..75 ppm/C (including copper terminals for `CSS2H-2512R-1L00x`, p1), not the resistive alloy TCR (±50 ppm/C, 20..60 °C).
`watts = 5 W` holds up to `70 °C` terminal temperature (`rated_where=terminal`); p3 derating curve drops linearly through `130 °C` (40%, 2 W) to `170 °C` (0%).
`amps` is not printed for `1L00F` (only 100 A for jumper `CSS2H-2512C-000`). `overload_watts = 25 W` is 5 x rated power for 5 s (ΔR max 0.50%, p1).
`thermal_voltage` ("Low thermal EMF", no value) and `theta` are not printed. `pulse_energy` has curves only on p4 (no single number).
`inductance` for material type `R` (Cu-Mn alloy) is `< 2 nH` (type `K` Fe-Cr is `< 5 nH`, p1).
`height` table lists `H max. = 0.78 mm` (`Y max. = 0.43 mm`) for `CSS2H-2512R-1L00x`, while the drawing labels `H ± 0.22 mm`; only `most=0.78` is recorded. Other resistance values differ in H (0.65..1.65 mm) and Y (0.43..1.20 mm).
Recommended Pad Layout (p2) shows Kelvin sense traces routed from the inner edges of the two solder pads (3.40 mm gap, 1.80 x 3.40 mm pads); `land_outer`/`land_centres` are not printed.
Load life ΔR max is 1.00% (2000 h max load, terminal temp 130 °C); ESD AEC-Q200-002 25 kV; MSL 1; AEC-Q200 compliant (p1).
