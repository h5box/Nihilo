Contradiction on floating I/Os: §7.3.2 (p. 17) states A/B have 288 kΩ typical weak pull-downs allowing inputs to be left floating, whereas Table 4-1 (p. 3) and Table 5.3 note 3 (p. 5) warn not to leave unused inputs floating.
`limits.csv` `absolute` for `A`/`B` is `-0.5V..4.2V` (Hi-Z/power-off), with `over-supply` `0.2V` (`VCCA+0.2V` for `A`, `VCCB+0.2V` for `B` in high/low state) and `counts_from` rows; note 3 (p. 4) allows exceeding to 4.2 V if output current rating is observed.
`max` on `A B` is `12mA` from Table 5.5 test current at `VCCA=VCCB=3V` (p. 6); Table 5.1 abs max continuous output current is `±50mA` (`±100mA` through VCC/GND).
All electrical/timing limits use `-40°C..125°C` (widest range). Combined `ICCA+ICCB` is `16uA` max (-40..125°C; `10uA` at -40..85°C, p. 6). Partial power-down `Ioff` is `±7.5uA` max (-40..125°C, p. 6).
`data_rate` `500 Mbit/s` is specified on p. 1 & 17 specifically for 1.8 V to 3.3 V translation. `delay` (`A` to `B`, `VCCA=VCCB=3.3V`, Table 5-8 p. 10) is `0.5..4 ns` (-40..125°C; `0.5..3 ns` at -40..85°C).
`input_capacitance` records I/O `CIO=5pF` (both A and B ports, p. 6); `DIR` control input `CI=4.4pF` (p. 6).
Thermal (Table 5.4, p. 5): `DBV` `RθJC(top)=137.2`, `ΨJT=64.0`, `ΨJB=80.4 C/W`; `DCK` `RθJC(top)=160.5`, `ΨJT=59.7`, `ΨJB=77.1 C/W`. No `RθJC(bot)` printed. ESD CDM is `±1000 V` (p. 4).
`values.csv` adds `part` column for differing `theta_jb` (`DBVR=80.2`, `DCKR=76.9 C/W`).
`source.csv` omits `.B`/`G4` plating variants and other packages (`DEA`, `DRL`, `DTQ`); Addendum dated 15-Jul-2026 (p. 26).
DBV0006A (rev G 08/2024, p. 39–40) and DCK0006A (rev D 11/2024, p. 30–31) land patterns give reference dims in parentheses; outer/inner pad spans are unprinted.
