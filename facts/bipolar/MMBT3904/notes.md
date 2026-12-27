Official JSCJ datasheet (`Rev. - 2.0`, 4 pages) prints no document number or date; PDF ModDate is 2020-05-14 (HTTP Last-Modified 2022-10-27).
Only `MMBT3904` is listed in source.csv; hFE ranks L (100-200) and H (200-300) on p1 are not printed as full orderable numbers. Packing `reel 3000` (7" reel) is on p4.
Maximum Ratings (p1) give `PC = 200 mW` and `RthetaJA = 625 C/W` at Ta=25C with no PCB size or copper area specified.
`ambient` in source.csv is left `-` because p1 lists only junction/storage temperature (`TJ, Tstg = -55 to +150 C`), not an operating ambient rating.
`collector_base` takes `VCBO = 60 V` (most) from Maximum Ratings on p1; Electrical Characteristics also gives `V(BR)CBO` min 60 V at IC=10 uA, IE=0.
`output_capacitance` (Cob), `input_capacitance` (Cib), and `base_voltage` (VBE(on)) are not tabulated on p1; only typical curves appear on p2 (`Cob/Cib` vs VCB/VEB, `IC` vs VBE), so left `-`.
`case.csv` `lead_length` uses `L1` (0.300-0.500 mm foot on the board), not `L` (0.550 REF total lead projection from body edge to tip).
On the SOT-23 suggested pad layout (p3, reference only, general tolerance +/-0.05 mm), only `1.9` mm between outer pads 1-2 is printed (not single-step pitch 0.95 mm), so `land_pitch` is left `-`.
