Series/Type `B722*` (untaped type `SIOV-S10K60`); no separate document number or revision letter printed, only Date `March 2018`.
Direct `tdk-electronics.tdk.com` PDF returned HTTP 403; downloaded clean March 2018 47-page EPCOS/TDK datasheet from distributor mirror (`agelectronica.lat`, Arrow.com footer).
Earlier May 2017 revision had `TA = 85 C` max ratings; June 2017 and March 2018 updated max ratings to `TA = 105 C` with no derating up to 105 C, and March 2018 added UL 1449 4th ed. `In = 1500 A` (8/20 us, 15 times).
`varistor` 90..110 V is `Vv (1 mA) = 100 V ±10%` (p6; 0.2..2 s pulse per p19). No leakage current value is printed in tables (only qualitative region A in the v/i plot).
v/i curve `60` on p25 (`SIOV-S10 ...`, upper worst-case protection level, traced from PDF vector path) gives 142 V (1 A), 160 V (10 A), 196 V (100 A), 291 V (1 kA); curve ends at 2500 A / 372 V.
At 25 A, the p25 upper-limit curve reads ~171 V vs `vc,max = 165 V` in the p6 table (~3.4% difference); curves `35` and `40` cross above curve `60` at high current.
Case `S10` (10 mm nominal disc): `case.csv` lists `B72210S0600K101` (`th_max=4.0`, `h_max=14.5`, lead stagger `a=1.4 mm` typ); across all 31 `B72210S*` orderables `th_max` spans 3.9–7.9 mm and `h_max` 14.5–15.0 mm.
No PCB hole diameter is recommended in the datasheet; wire diameter `d` is 0.8 ± 0.05 mm. Straight leads (digit 13 = 1), bulk packing (digit 14 = 0, qty unprinted).
`B72210S*` parts ≥ K115 have CSA approval (p2); K11..K680 have CQC. Storage temperature is -40..+125 C; electric strength ≥ 2.5 kVRMS; insulation resistance ≥ 100 Mohm (p2).
