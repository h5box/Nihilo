Primary PDF is the 2-page Amass product spec mirrored for LCSC C3040688 (no document number, revision, or printed date; PDF metadata CreationDate 2019-11-11).
Inside, the part is written `XT90PB30-M.G.*` with key `G`=0.03 um Au, `*`: `Y`=yellow, `B`=black (`XT90PB-M.G.Y` is not printed in full).
No pin numbers are printed; the housing is marked `+` on the flat/square end (pad 1, x=0) and `-` on the chamfered end (pad 2, x=11.00) in the p1 photo and first-angle drawing.
`volts` is 500V DC, labeled `耐电压` (UL1977) on p1 with no separate rated-voltage or 1-min AC withstand row, so `withstand` is `-`.
Other p1 ratings: momentary current 60A (`1min <80C`), insulation resistance 2000 Mohm, temp rise 30A 4h <60C, creepage 5.20 mm, force 3.5-6.5 kg, IP40, salt spray 48 h, UL/CE/RoHS 2.0, PA66 UL94-V0, H59-1 brass.
Section 6 wire table headers say `mm²` (misprint for AWG `#`) with 8# (55A/60A), 10# (50A/55A), 12# (45A/50A) at 60C/85C rise; entered as `wire` 8..12 AWG though this is a PCB-mount connector.
Dimensions differ between drawings: p1 outline gives 21.30x10.70 (over raised ribs/bosses) and 20.70 height; p2 gives 20.80 main length, 2-phi5.70 pins, 11.00 pitch; p2 hole diagram gives 4.90 from hole 2 to chamfered end and 4.95 half-width (9.90 main width).
`lands.csv` shows only the two phi6.00 mounting holes (`安装孔示意图`, p2); no copper pad diameters are printed, so `width`/`height` are `-`.
Older Amass V1.2 `XT90PB-M` PDF (bto.pl, metadata 2017-06-19) lists 45A rated, 90A momentary, 0.30 mohm, 1000 cycles, 23.50 overall height (20.70 + 2.80), 9.90 width, and no PCB hole drawing.
