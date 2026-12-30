`hold` (p.2 Temperature Rerating table, 9 ambient temperatures from -40 °C to 85 °C): note the table says the rerating data is for reference only; values are entered as `typical` (single value per temperature). For `1206L110TH`, 60 °C reads `0.80` A (confirmed at 5× zoom).
`lead_width` (p.4 Dimensions): the end metallization wraps across the full body width `B` (`1.50..1.80 mm`), so `lead_width` is written as `1.50..1.80 mm`. Dimension `E` (`0.05..0.45 mm`, Bottom View) is the horizontal depth of the semicircular edge castellation notch, NOT `lead_width`.
`trip_current` (p.1 Electrical Characteristics): column header is `I_trip (A)` with no MIN label, so written in `typical`; footnote defines it as "minimum current at which the device will trip in 20°C still air".
`amps` (`I_hold`) footnote (p.1): "maximum current device will pass without tripping in 20°C still air".
`case.csv` Pad Layout (p.4): only `1.00 mm` (`land_length`), `1.80 mm` (`land_inner`), and `1.80 mm` (`land_width`) are printed; `land_outer` and `land_centres` are left `-` per section 6.
`source.csv` includes the 3 other p.4 ordering numbers sharing the `1206L-0.75` height (`C = 0.45..0.75 mm`): `1206L035YR`, `1206L035/16YR`, and `1206L050/15YR`. No other part shares `1206L-0.60` (`C = 0.30..0.60 mm`).
Other specs: agency approvals cURus E183209 and TUV R50119118 (p.1); max surface temperature in tripped state `125°C`, MSL 1, matte tin finish (p.3); markings `F` (`1206L050`) and `H` (`1206L110TH`).
Footnote 1 on p.1 notes older references may include `-C` in the part number (omitted when ordering).
