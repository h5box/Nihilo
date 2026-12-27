Source: official onsemi datasheet BC846BDW1T1/D Rev. 16 (September, 2026; 9/8/2026; 14 pages). Covers BC846BDW1, BC847BDW1, BC848CDW1 in SOT-363 (SC-88, Case 419B-02 Issue Z, doc 98ASB42985B, dated 18 APR 2024).
`source.csv` lists all 21 full orderable numbers from p10 (`S`/`NSV` automotive AEC-Q101 prefixes, `-NC` variants added in Rev. 16 with no description in the datasheet, and discontinued `NSVBC848CDW1T1G`). No operating ambient range is printed (`-55..150 C` is `TJ, Tstg`).
`BC847BDW1T1G` (rank B, marking 1F) and `BC847CDW1T1G` (rank C, marking 1G) share all ratings except `gain` (`hFE`), so `values.csv` includes a `part` column.
`watts` uses total device dissipation 380 mW at TA=25 C on FR-5 1.0x0.75x0.062 in board (matching RθJA=328 C/W); per-device dissipation is 250 mW (p1). Derates 3.0 mW/C above 25 C.
`peak-amps` (ICM), `theta_jc`, and `theta_jl` are not printed. `input_capacitance` (Cib) is not tabulated on p2 (only plotted as a typical curve in Fig. 20 on p6).
Typo in datasheet: Fig. 35 Active Region SOA (p9) prints negative signs on IC and VCE axes for these NPN transistors (likely copied from a complementary PNP datasheet).
