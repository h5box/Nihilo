Primary PDF is onsemi `DTC114E/D` Rev. 11 (October, 2026, 15 pp.); Farnell mirrors older Rev. 7 (Oct 2016), whose Case 318 Issue AR footprint had `3X 0.80` x `0.90` pads vs Issue AV (01 DEC 2026) `3X 0.56` x `0.95` pads.
`source.csv` lists all 8 SOT-23 ordering numbers from Table 1 (p.2); `S` prefix denotes AEC-Q101 automotive qualification and `-NC` suffix is unexplained in the datasheet.
No ambient operating temperature range is printed; Table 2 (p.3) gives `TJ, Tstg = -55 to +150 C` (so `source.csv` `ambient` is `-`).
`watts` (246 mW), `theta-ja` (508 C/W), and `theta_jl` (174 C/W) use Note 1 (FR-4 @ Minimum Pad, smallest board); Note 2 (1.0 x 1.0 in. pad) is 400 mW, 311 C/W, 208 C/W.
`gate` is `-` because no `VEBO` rating is printed for this BRT; p.1 Maximum Ratings instead lists input-pin `VIN(fwd) = 40 Vdc` and `VIN(rev) = 10 Vdc` (through internal R1/R2; Table 3 p.4 tests `IEBO` at `VEB = 6.0 V`).
`shunt_ohms` takes `R2 = 10 kohm` typ from the p.1 title; Table 3 (p.4) prints `R1 = 7.0/10/13 kohm` and `R1/R2 = 0.8/1.0/1.2` rather than `R2` min/max.
`collector_base` uses p.1 `VCBO = 50 Vdc` max; p.4 also lists `V(BR)CBO = 50 Vdc` min (`IC = 10 uA, IE = 0`).
Table 3 (p.4) has column inversions/misprints for `Vi(off)` (TYP 1.2, MAX 0.8 Vdc) and `Vi(on)` (MIN 2.5, TYP 1.8 Vdc); neither is `base_voltage` (`VBE(on)`).
`Cob` appears only as a curve (Fig. 4, p.5), not a table, so `output_capacitance` is `-`. `peak-amps`, `base_saturation`, `transition`, `input_capacitance`, and `theta_jc` are not printed.
`case.csv` `pitch` is 0.95 mm per `forms.md` SOT-23 rule (matches footprint `0.95 PITCH`); outline table `e = 1.78/1.90/2.04` mm is pin 1 to pin 2.
