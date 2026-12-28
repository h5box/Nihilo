Source is the official 4-page Abracon ABS06 datasheet from abracon.com (`REVISED: 11-23-20`; no document number or revision letter printed, so `document=-`, `revision=-`, `date=11-23-20`).
Order number `ABS06-32.768KHZ-9-1-T` decoded from p. 1 key: `9` = 9 pF load capacitance, blank operating temp = -40 ~ +85 C, `1` = ±10 ppm tolerance @ +25 C (tested at 0.5 uW), `T` = Tape & Reel (3000 pcs/reel).
`esr` uses the `-40 ~ +85°C` option row (`90 kohm` max), not the extended-temp `-40/+125` or `-55/+125` row (`110 kohm` max).
`parabola` is printed as `Temperature Coefficient: -0.04 / -0.03 / -0.02 ppm/T²` (p. 1); copied with printed negative signs in unit `ppm` per `forms.md`.
`shunt` (C0), flat `stability`, and internal `capacitors` are not stated in this datasheet (`-`).
Additional specs not in form (p. 1): Flexural Mode (Tuning Fork), Storage Temp `-55°C to +125°C`, Q value `9000` min, Insulation Resistance `500 MΩ` min `@ 100Vdc ± 15V`, MSL N/A (hermetically sealed).
`case.csv` uses mm values in parentheses from p. 2 (`Dimensions: inches (mm)`); chamfer is not shown on drawing. Recommended land pattern only prints `land_length=0.75`, `land_inner=0.7`, `land_width=1.4` mm (`land_outer` and `land_centres` are not printed, `-`).
