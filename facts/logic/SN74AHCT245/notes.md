SN74AHCT245 is an octal bidirectional bus transceiver with 3-state outputs (`function=buffer`, `gates=8`, `gate_inputs=1`, `A1..A8`/`B1..B8` marked `bidir`).
Main datasheet is SCLS233S (Rev S, July 2023; originally Oct 1995); addendum (pp. 13-15) is dated 18-Sep-2026 and pack materials (pp. 16-18) 10-Aug-2026.
PW (TSSOP-20) addendum includes obsolete `SN74AHCT245PW`; excluded plating-only variants: `PWR.A`, `PWRE4`, `PWRG3`, `PWRG3.A`, `PWRG4`, `PWRG4.A` (`PWRG3` has SN finish and K0=1.6 mm vs 1.4 mm on p. 16).
All SN74AHCT245 addendum rows list `Op temp (°C) = -40 to 125`; electrical/switching limits take the widest range column (`Recommended SN74AHCT245 -40°C TO 125°C`, e.g. `VOH=3.7 V` vs `3.8 V` at `-40..85°C`).
Control inputs (`DIR`, `nOE`) are overvoltage-tolerant (`VI` `-0.5..7 V` abs max, `0..5.5 V` operating; `above_supply=yes`), while `A/B` I/Os are limited by `VO` (`-0.5..VCC+0.5 V` abs max, `0..VCC` operating).
Abs max `IO` is `±25 mA` and `VCC`/`GND` current is `±75 mA` (p. 4), whereas non-normative §9.2.2 (p. 10) recommends max `25 mA` per output and `50 mA` total; recommended `IOH`/`IOL` is `±8 mA`.
`input_capacitance` takes `Ci` (`DIR`/`nOE`, `2.5 pF` typ, `10 pF` max at 25°C and `-40..85°C`; `-40..125°C` cell is blank); `Cio` (`A/B`) is `4 pF` typ (p. 5).
`delay` uses `tPLH`/`tPHL` (`A<->B`) at `CL=15 pF` (`1/4.5/10 ns`); at `CL=50 pF` it is `5.3 ns` typ / `11 ns` max (p. 6).
`II` is tested over `VCC=0..5.5 V` (`±1 µA`, footnote 1 applies to MIL-PRF-38535), not a dedicated `Ioff` spec for `A/B` outputs, so `off_current` is `-`.
No `watts`, `junction` (`Tstg=-65..150°C` only), or `RθJC(bot)` (`n/a` for PW) is specified; CDM ESD is `±1000 V` (p. 4).
