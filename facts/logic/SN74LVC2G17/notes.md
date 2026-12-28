Misprint in Table 4-1 (p. 3): pin 3 (`2A`, type I) is described as "Ground Pin" and pin 2 (`GND`, type G) is described as "Input channel 2"; Fig. 4-1 correctly shows 2=`GND`, 3=`2A`.
`limits.csv` `absolute` for `1Y 2Y` is `-0.5V..6.5V` (power-off/Hi-Z), with `over-supply` `0.5V` (`VCC + 0.5V` in high/low state) and `counts_from` `VCC`.
`max` on `1Y 2Y` uses `24mA` (largest of 16/24 mA at `VCC=3V`, Table 5.3, p. 4); Table 5.1 absolute continuous output current is `±50mA` (`±100mA` through VCC/GND).
`delay`, `input_rise` (`VT+`), and `input_fall` (`VT-`) use the widest range `-40°C..125°C` (p. 5–6). At `-40°C..85°C` (Sec. 5.6), max `tpd` is `9.3/5.7/5.4/4.3 ns` (headline p. 1 quotes `5.4ns` at 3.3V).
Test loads for `tpd` (Fig. 6-1, p. 8): `1.8V`: 30pF/1kΩ; `2.5V`: 30pF/500Ω; `3.3V`: 50pF/500Ω; `5V`: 50pF/500Ω.
Schmitt-trigger inputs give `VT+`/`VT-` thresholds (`input_rise`/`input_fall`), not `VIH`/`VIL`; hysteresis `ΔVT` (p. 5, -40..125°C) is `0.3..0.8V` (1.65V), `0.35..0.9V` (2.3V), `0.4..1.1V` (3V), `0.6..1.3V` (4.5V), `0.7..1.4V` (5.5V).
`RθJC(top)=155.0 C/W`, `ΨJT=84.2 C/W`, `ΨJB=137.9 C/W` (Table 5.4, p. 5); no bottom pad or `RθJC(bot)` printed. ESD CDM is `1000 V` (p. 4).
`Cpd` at 10 MHz, 25°C (Sec. 5.8, p. 6): `17/18/19/21 pF` at `1.8/2.5/3.3/5V`.
DBV0006A outline (p. 25, rev G, 08/2024): note 3 excludes mold flash (≤0.25 mm/side); note 4 allows leads 1,2,3 wider than 4,5,6. Land pattern (p. 26) shows reference dims in parentheses, no outer/inner span printed.
`source.csv` omits `.B`/`G4` plating variants and other packages (`DCK`, `DRY`, `DSF`, `YZP`); Addendum dated 22-Dec-2026 (p. 18–19).
