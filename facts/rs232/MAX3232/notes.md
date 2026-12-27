`MAX3232CPW` (Obsolete) and `MAX3232CPWR` (Active) share `TSSOP-16` and differ from `MAX3232IPWR` only in `ambient` (`0C..70C` vs `-40C..85C`); `.A`, `E4`, `G4` plating variants and `D`/`DB`/`DW` packages are omitted.
Package option addendum (p.15) is dated `23-Dec-2025` and tape-and-reel info (p.17-18) `25-Dec-2026`, newer than main datasheet `SLLS410O` (`JUNE 2021`).
The `±15 kV` ESD rating on `RIN`, `DOUT`, and `GND` (p.1, p.4 Table 6.2) is HBM only, not IEC 61000-4-2; `esd-bus` is `-` and `esd-hbm` is the lowest pin rating (`3000V`). CDM is `1000 V`.
No power dissipation (`watts`), thermal shutdown, or shutdown mode/current is specified; section 9.2.2 (p.12) erroneously mentions `FORCEOFF` and `FORCEON` pins that MAX3232 lacks.
`C1+`, `C1-`, `C2+`, `C2-` are absent from Absolute Maximum Ratings (p.4); `V+ - V-` max is `13 V` and storage temperature is `-65` to `150 °C`.
`operating` `VCC` is `3V..5.5V`, split in Table 6.3 (p.4) into `3..3.6 V` (nom `3.3 V`) and `4.5..5.5 V` (nom `5 V`); `ICC` (p.5) lists `VCC = 3.3 V to 5 V`.
`receiver_rise`/`receiver_fall` take the first row (`vcc=3.3V`, p.6); at `vcc=5V`, `VIT+` is typ `1.8 V`/max `2.4 V` and `VIT-` is min `0.8 V`/typ `1.5 V` (`Vhys` typ `0.3 V`). `max` for `ROUT1/ROUT2` uses `VOL` test current `1.6 mA` (`IOH` is `-1 mA`).
`pump_capacitor` takes Table 9-1 row 1 (`vcc=3V..3.6V`: `C1-C4 = 0.1 µF`); `5 V ± 0.5 V` uses `C1 = 0.047 µF`, `C2-C4 = 0.33 µF`; `3-5.5 V` uses `C1 = 0.1 µF`, `C2-C4 = 0.47 µF`.
On `PW0016A` (p.27), the lead span is labeled `6.6 / 6.2 TYP` without separate MIN/MAX marks; read as `6.2 mm` least and `6.6 mm` most per TI's MAX-over-MIN convention. `VOL` (p.5) prints `-5` MIN, `-5.4` TYP (magnitude order).
