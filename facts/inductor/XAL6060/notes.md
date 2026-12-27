Document prints `Document 887-1 Revised 02/25/26` on p1 (`887-2`..`887-4` on p2-p4) with no separate revision letter; `revision` is `-`, `date` is `02/25/26`.
Table lists 8 XAL6030 and 8 XAL6060 parts with trailing `_` (`ME_`); only `XAL6060-333MEC` is printed in full (footnote 1, p1), so only it is added to `source.csv`. Codes `T`/`S` (special-order terminations), `B` (less than full reel, phased out to `C`), and `D` (13" reel, 750 pcs, factory order) are key codes only.
`amps` uses 40C rise `Irms` (11A for -472, 7.0A for -103) matching the ambient spec; 20C rise values are 8.0A (-472) and 5.0A (-103) (p1). On -472, 40C-rise `Irms` (11A) exceeds `Isat` (10.5A); Coilcraft notes `Irms` is for reference, not an abs max rating.
`ambient` is `-40C..125C` (with 40C rise `Irms`); max part temperature (ambient + temp rise) is +165C (p1). Storage: -55C..+165C (component), -55C..+80C (tape & reel).
`volts` is 60V (p1); footnote 7 notes voltage capability varies by part and may be higher.
Test conditions (p1): L at 1 MHz, 0.1 Vrms, 0 Adc; DCR by micro-ohmmeter; SRF on Agilent/HP 4395A; electrical specs at 25C; Isat = 30% (typ) L drop at 25C.
Package bar marks terminal direction and start (short) lead; connect high dv/dt here for lowest EMI (p4).
Body is narrower across terminals (`6.36 ±0.2 mm`) than along them (`6.56 ±0.2 mm`). Gap between recessed bottom pads is `2.79 ±0.25 mm` (no `case.csv` field); `span` uses body width since pads do not protrude.
Height max `6.1 mm` is for mounted optional Sn-Pb / Sn-Ag-Cu finishes; before mounting may be +0.13 mm (p4 fn *). Weight for XAL6060: 1.0-1.6 g (p1, p4).
Packaging for `C` (7" reel): 250 pcs/reel, 16 mm plastic tape, 12 mm pitch, 6.23 mm pocket depth (p4).
