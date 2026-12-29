Official Infineon datasheet (Rev. 2.86, 2012-04-17, 9 pages); no document number is printed.
The p. 1 ordering table lists base type `BSS138N` with two tape-and-reel codes (`H6327: 3000`, `H6433: 10000`, marking `SKs`); `source.csv` lists `BSS138NH6327` from `list.csv`.
`theta-ja` is printed as `350 K/W` max (minimal footprint, p. 2), recorded as `350C/W`.
`on_ohms` has two rows at `vgs=4.5V`: `id=0.03A` (typ 3.3, max 4.0 ohm, taken per rule 6d) and `id=0.19A` (typ 3.5, max 6.0 ohm).
No `on_ohms` row above 100C is printed in any table (`on_ohms_hot` is `-`; Fig 9 is a curve only).
`transconductance` condition is `|VDS|>2|ID|RDS(on)max, ID=0.18A` (no numeric `vds`, so `vds=-`).
`gate_charge` uses `VGS=0 to 10 V` and `VDD=48 V` (written `vgs=10V vds=48V`).
No `case_amps` (`TC=25C`), `theta_jc`, `theta_jl`, or `gate_ohms` are printed; ESD sensitivity (p. 1) is JESD22-A114 HBM Class 0 (`<250V`), no gate protection diode (`gate_diode=no`).
Package `PG-SOT-23` (p. 8) `height` is `1.1 MAX.` (overall seated height, including `0.1 MAX.` standoff); `lead_length` is not dimensioned.
Footprint (p. 8) prints pad size `0.9 x 0.8 mm`, inner gap `1.1 mm`, and same-side pad-to-pad gap `1.2 mm` (no `land_pitch`, `land_centres`, or `land_outer`).
