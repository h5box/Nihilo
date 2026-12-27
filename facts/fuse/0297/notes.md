Source is the 1-page Littelfuse `MINI® Blade Fuses Rated 32V` datasheet served by LCSC; no document number, revision, or date is printed, so those are `-`.
`0297xxx.WXNV` is the Silver Plated (`MINI`) version (Ag-plated zinc alloy, PA66 housing, Package Size 3000; packing style not named so `packing` is `-`), not `MINI Sn` (`.WXT`). Only the 2 listed numbers appear in `source.csv` because tables use `0297xxx` / `02970xx._` placeholders.
No speed rating word (`fast`/`slow`/etc.) is printed, so `speed` is `-`; no AC voltage rating is printed, so `volts_ac` is `-`.
`ambient` uses Component Level Temperature Range (-40 C to +125 C); System Level Temperature Range is -40 C to +105 C (footnote states Ag-plating allows up to 150 C at the terminal interface, vs ~130 C for Sn).
Temperature Rerating Curve (p1) derates linearly from ~110% at -40 C through 100% near 20-25 C to ~85% at 125 C.
Housing colors: `0297010.WXNV` (10 A) is red, `0297020.WXNV` (20 A) is yellow. `opening` at 110% removes the comma (`360000` s min).
Blade thickness is 0.825 mm (end view, not mapped to `case.csv`); blade center pitch is not printed (not computed from 10.9 and 2.8); `height` (8.8 mm) is body height above the 7.5 mm plug-in blades.
