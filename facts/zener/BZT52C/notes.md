Maker website (www.ichjc.com, 宏嘉诚 / R+O) renders its product table client-side, so this form uses the manufacturer Rev:1.0 PDF served by distributor SemiKey (PDF metadata CreationDate 2024-12-20; no date or document number printed on pages).
No operating ambient temperature range is given (only Tstg and Tj of -55 to +150 C on page 1), so ambient in source.csv is `-`.
`IZM` on page 2 prints `5` mA for BZT52C5V1 (and copies `IZT` across every row: 5/2/5 mA), which appears to be a misprint given PD=350 mW; copied as printed per rule 11.
Page 1 Maximum Ratings gives PD=350 mW (no PCB area stated) and RthetaJ-A=357 C/W, whereas page 3 Fig. 1 and Fig. 2 are labeled `PD=500mW`.
`VF` (0.9 V at IF=10 mA) appears inside the page 1 Maximum Ratings table, so it is recorded in `most`.
Page 1 defines `ZZT` and `ZZK` as Maximum Zener Impedance, so `slope` and `knee` go in `most`; `IR` (2 uA at VR=2.0 V) has no "Max." label on page 1 or page 2, so it is placed in `typical` per rule 4, though Fig. 4 shows much lower typical leakage.
`drift` prints min/max temperature coefficient `@ IZTC(mV/C)` without stating the `IZTC` value; note rows BZT52C43–C75 all repeat 10.0 to 12.0 mV/C.
`capacitance` appears only as curves on page 3 (misnumbered as a second `Fig.3`), not in a table, so left `-`.
Page 4 `Package Outline Dimensions` Inches column contains misprints for `D` (0.140–0.152, copied from `A`), `E` (0.037–0.053, copied from `D`), and `G` max (0.008 for 0.45 mm); millimetres are used here.
