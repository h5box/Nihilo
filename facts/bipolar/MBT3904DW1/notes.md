Ordering table (p1) prints `MBT3904DW1T1G,` with trailing comma; omitted. Included `SMBT3904DW1T1G`, `NSVMBT3904DW1T3G` (AEC-Q101 S/NSV prefixes, same specs), and discontinued `MBT3904DW2T1G` (Rev 12, p1/p8).
`MBT3904DW2T1G` uses STYLE 27 pinout (1=B2, 2=B1, 3=C1, 4=E1, 5=E2, 6=C2, p1/p10), different from `MBT3904DW1T1G` STYLE 1.
`source.csv` `ambient` is `-` (no Op Temp in ordering table and no Recommended Operating Conditions; p1 only gives TJ, Tstg -55..150 C).
`limits.csv`: `watts` (150 mW) and `theta-ja` (833 C/W) are on FR4 with minimum recommended footprint (Note 2, p1). ESD is listed as HBM Class 2 / MM Class B (no voltage).
`peak-amps`, `base_voltage` (VBE(on) only in Fig 17 curve, p6), `theta_jc`, and `theta_jl` are not printed in tables.
`values.csv`: `collector_base` uses p1 Maximum Ratings VCBO = 60 V (`most`); p2 V(BR)CBO is 60 V min at IC=10 uA, IE=0.
`case.csv` SOT-363 / SC-88 (CASE 419B-02, Issue Z, p9): `2.50` mm in footprint is outer-to-outer (`land_outer`); `land_centres` and `land_inner` not printed.
