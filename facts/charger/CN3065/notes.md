Chinese-language maker datasheet REV 1.0 from LCSC (C45284), 11 pages; no document number, no date printed (PDF metadata CreationDate is 2009-09-16), no ordering table, and no packing quantity.
PDF metadata title says "USB-Compatible Lithium-Ion Battery Charger with Thermal Regulation" (template leftover); actual page 1 title names CN3065 as a solar-powered single-cell Li-ion charger.
Page 4 misprints thermal resistance as SOP8 ("TBD") instead of DFN-8; dissipation, theta-ja, and ESD-HBM are not given (`-`).
`limits.csv` `amps` is `900mA` per forms.md (typical `IBAT` at the only table resistor `R_ISET=2K`, p. 5); text on pp. 1 and 6 claims up to `1000mA`, and `R_ISET=2K` max is `1080mA`.
`nCHRG` and `nDONE` have no abs-max, recommended, or guaranteed `VOL`/`IOL` min rating; p. 5 gives only `10mA` typ at `0.3V` (`limits.csv` `max` is `-`; `status_low` is `0.3V` at `isink=10mA`).
`VTEMP` (p. 5) is a single falling threshold at `43.5/46/48.5 %VIN` (p. 8 derives NTC divider for over-temperature at `46%xVIN`, no separate cold threshold or hysteresis); recorded as `hot_threshold`, `cold_threshold` is `-`.
`end_current` is `10%` from pp. 1/6/7 text; p. 5 prints `Vterm=0.18/0.22/0.26V` on `ISET` at `VIN>4.45V` rather than current. `VRECH` is printed as `VREG-0.15V` (recorded as `0.15V`).
Only one `IVIN` row is printed (`400/650/950uA` at no load on `BAT`); no separate end-of-charge standby current row exists. `Vuvlo` is falling (`3.7/3.9V`) with `0.1V` hysteresis; `lockout_rise` is not printed.
Exposed pad `EP` is omitted from the pin table (p. 4) but p. 10 requires soldering it to PCB ground (`pins.csv` lists `EP` as `ground`; `case.csv` `pads=9`). No recommended land pattern is printed.
`FB` Kelvin sense pin allows raising `VREG` via `Rx` between `FB` and `BAT` (`Vbat = 4.2 + 3.04e-6 * Rx`, pp. 2/7); p. 5 `VREG` (`4.158/4.2/4.242V`) is with `FB` tied to `BAT`.
