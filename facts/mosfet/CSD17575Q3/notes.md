SLPS489A (June 2014, rev August 2014) has an appended TI Package Option Addendum dated 10-Nov-2025 (p11) and disclaimer (p12); `.B` orderables omitted per lead-plating rule.
`source.csv` ambient: p11 lists `-` in Op temp for `CSD17575Q3`, whereas `CSD17575Q3T` (and `.B` rows) list `-55 to 150`.
`limits.csv` `theta-ja`: p1 AMR fn(1) prints Typical 45C/W (1 in^2 2 oz Cu, 0.060 in FR4, matching 27A/2.8W); p3 Table 5.2 prints MAX 55C/W (same board, typo "1.5-inches x 1.5-inches thick FR4 PCB"); p4 also shows Max 160C/W (min pad). Chose 45C/W (typical before max per forms.md s4).
`values.csv` `case_amps` (182A) and `case_amps_package` (60A) are single `VALUE` rows in p1 AMR table, placed in `most`.
`values.csv` `on_ohms_hot`: no table row above 100C (only Fig. 7/8 curves on p5-6), so `-`.
`values.csv` `gate_diode`: `no` (p1 schematic shows no gate diode); p7 has only TI's generic "limited built-in ESD protection" caution boilerplate.
`case.csv` (`VSON-CLIP-8`): `pads=9` counts 8 perimeter pins + EP. On p9 (sec. 7.2, top view), pads 5-8 merge with EP into a single notched drain copper plane (2.450x1.900 body + four 0.500x0.410 fingers; total 3.500 overall), not equal rows of 0.500x0.630 pads, so the land pattern is in `lands.csv` (9 touching rectangles, origin at pad 1 center) and `case.csv` `land_*` are `-`.
