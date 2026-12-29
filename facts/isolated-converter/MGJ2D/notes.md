Source PDF footer prints `KDC_MGJ2_M01 Page X of 13`, but the file has 12 pages (page 13 disclaimer/copyright omitted; no printed date; PDF metadata CreationDate 2022-11-01).
Ambient contradiction: p2 table states -40..100°C for all output types (and Rated Power says TA=-40°C to 100°C), while p7 Temperature Derating Graphs restrict `051505` (with `052005` etc.) to -40..95°C full output current with a vertical cutoff and no sloped derating curve; `limits.csv`, `source.csv`, and `derating_start` use 95°C.
Other 5V variants on p7: `051515`, `051802`, `052003` end at 85°C; `051509` is in "All other variants" (100°C).
Dual output: `amps` is Output 1 (80mA at +15V); Output 2 is 40mA at -5V. Rated power is 2W max (p2).
`accuracy` at `load=100%` is -4%..1% on both positive (p8) and negative (p10) output voltage tolerance envelopes (at 10% load: +15V is 2%..4%, -5V is 3%..5%).
Below 10% load, output voltage rises (typically to 1.25x nominal below 5% load, p6). `free_current` and `drift` are not given.
`ripple` (30mV typ, 50mV max) is peak-to-peak using the p5 test circuit. `line_regulation` is printed as 1.0 typ / 1.2 max %/%.
`isolation` qualification test is 5200 VDC for 1 min (also 100% production tested 1 s; continuous non-safety barrier withstand 2400 VDC). UL60950: reinforced 150 Vrms, basic/supplementary 300 Vrms; ES60601-1: 1 MOOP 300 Vrms, 2 MOOP/1 MOPP 200 Vrms (p2-3).
Start-up time for MGJ2D051505SC into 10uF (2.2us Vin rise) is 3ms typ; starts into 47uF..220uF with increased start times (p6).
Package `SIP-7` is a 7-position SIP with 5 populated pins (1, 2, 5, 6, 7); pin cross-section 0.50±0.05 x 0.25±0.05 mm, standoff 0.40 mm min. Footprint drawing on p12 misprints `x4 HOLES` while drawing 5 holes (drill 1.00..1.15 mm; `lands.csv` uses midpoint 1.075 mm; `case.csv` leaves `land_*` as `-`).
