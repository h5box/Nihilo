PDF is ADI Rev. A (`D08485-0-6/16(A)`, 6/2016) fetched from `static.chipdip.ru/lib/322/DOC030322257.pdf` (`analog.com` unreachable); file has 17 pages because page 17 is a Mouser distributor sheet appended to the 16-page datasheet.
`ADG1419BRMZ-REEL7` is in 8-lead MSOP (`RM-8`), which has NO `EN` pin (pin 5 is `NC`); `ADG1419BCPZ-REEL7` (LFCSP `CP-8-4`, has active-high `EN` and EPAD tied to `VSS`) is omitted from `source.csv` as a different case.
Table 5 (p.7) gives `VDD to VSS` max 35 V, analog inputs `VSS - 0.3V to VDD + 0.3V or 30 mA`, and digital inputs `GND - 0.3V to VDD + 0.3V or 30 mA`; `VSS` operates from -16.5V..-4.5V (dual) or 0V (single, p.5).
Table 5 gives continuous current per channel as `Data in Table 4 + 15% mA`; `amps` records Table 4 MSOP-8 25°C rating (`215 mA` at ±13.5 V, p.6; 135 mA at 85°C, 80 mA at 125°C) without computing +15%. Peak current (1 ms, 10% duty) is 400 mA for MSOP-8.
`on_ohms` uses `vcc` = total rail span (30 V for ±15 V, 12 V for +12 V, 10 V for ±5 V); 25°C max RON is 2.4 / 4.6 / 5.2 ohm respectively.
`off_leakage` records `IS (Off)` (first line, 0.1 nA typ / 75 nA max); `ID (Off)` is 0.2 nA typ / 100 nA max. `off_capacitance` records `CS (Off)` (19 pF typ); `CD (Off)` is 44 pF typ.
Because MSOP-8 has no `EN` pin, `on_time` records `tTRANSITION` (130 ns typ / 220 ns max at ±15 V) and `off_time` is `-`; LFCSP-only `tON (EN)` = 85/140 ns and `tOFF (EN)` = 115/180 ns.
`supply_current` records `IDD` with inputs at 0 V or `VDD` (0.002 uA typ / 1.0 uA max); with 5 V logic input, MSOP-8 `IDD` is 58 uA typ / 95 uA max (p.4).
`theta_jc_bottom` is `-` because MSOP-8 has no exposed pad (Table 6 lists `θJC = 44 °C/W` without side for MSOP-8).
`MSOP-8` (`RM-8`) `height` is 1.10 mm MAX (seated; body 0.75..0.95 mm, standoff 0.05..0.15 mm); no recommended land pattern is printed in the datasheet.
