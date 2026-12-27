Source is `SBAS640C` (Rev C, revised June 2026); `ti.com` Package Option Addendum omits `.A`/`.B` plating variants in `source.csv` (and omits `TO-92`/`LPG` package variants).
`DRV5055A8QDBZR` prints `66mV/mT` on p. 1 vs `66.6 mV/mT` typ in Section 5.6 p. 6 (used `66.6mV/mT` in `source.csv`).
`operating` `VCC` has TWO isolated ranges (`3V..3.63V` and `4.5V..5.5V`, p. 4); the gap `3.63V..4.5V` contains a crossover threshold near 4 V (p. 13).
`startup_time` (`tON`) was removed from Section 5.5 in Rev C (see Rev History p. 20); p. 13 defines `tON` without a numeric value, and `td` = 10 us on p. 5 is propagation delay.
`rest_drift` is `-` because `VQΔT` is a formula (`±1% × VCC`, -40..125 °C) and `VQΔL` is in `%` (`<0.5%` typ, `1%` max at 1000 h).
`noise` uses the first printed value in allowed units (`BN` = `0.12 mT` pp at `VCC=5V`, p. 5); `BN` at `3.3V` is `0.2 mT` pp, `BND` is `130`/`215 nT/√Hz`, and output-referred `VN` is `12 mV` pp (`A1`) / `1.5 mV` pp (`A4`).
`range` is printed as `±21 mT` / `±22 mT` (`A1`) and `±169 mT` / `±176 mT` (`A4`) in TYP; `±` dropped per rule 1.4.
`supply_current` uses the first line (`VCC=5.0V, B=0mT`: `3 mA` typ, `5 mA` max); at `3.3V` it is `2 mA` typ, `4 mA` max.
`theta_jc_bottom` is `-`: p. 4 prints only `RθJC(top)` (`66 C/W`) for `SOT-23 (DBZ)` and the package has no exposed bottom pad.
`QDBZT` variants are marked Obsolete on pp. 22–23; `QDBZR` variants are Active (`reel 3000`). Note `linearity` is `±1%` typ, `SSE` symmetry error `±1%` typ, `SRE` ratiometry error `-2.5..2.5%`.
