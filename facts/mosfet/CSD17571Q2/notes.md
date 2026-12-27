Package Option Addendum (p. 11, dated 10-Nov-2025) also lists `CSD17571Q2.B` and `CSD17571Q2G4.B`, excluded as TI `.B`/`G4` lead-finish variants.
Package is TI WSON (DQK), "SON 2 x 2 mm"; p. 11 lists 6 pins, while p. 8–9 show 6 outer leads plus two unnumbered underside exposed pads (`EP` = Drain `D`, `EP2` = Source `S`), so `pads` is 8.
`below_*` and `land_below_*` record the main Drain pad (`D1xE1` = `0.950x1.000` mm nom, PCB `1.050x1.100` mm). The smaller Source pad is `D2=0.300` mm x `(E2+E3)=0.750` mm on p. 8; on p. 9 its height is `0.85` mm (0.174 mm / 0.366 mm gaps) and its horizontal width is not dimensioned.
`theta-ja` is `65 C/W` (max, 1 in² 2 oz. Cu FR4) from Section 5.2 Thermal Information (p. 3, also p. 4); note p. 1 footnote (1) states `RthetaJA = 50` on the same 1 in² PCB for `ID=7.6 A` and `PD=2.5 W`, p. 4 min-pad gives max `235 C/W`, and Fig. 1/10 print typical `190 C/W` (min Cu).
`case_amps` is `-` (no TC=25 °C silicon current is printed); `case_amps_package` is `22 A` (`typical` per rule 4) from p. 1 Absolute Maximum Ratings "Continuous Drain Current (Package Limit)".
`on_ohms_hot` is `-` (only normalized curve Fig. 8, no table); `plateau`, `diode_current`, and `theta_jl` are not printed.
`gate_diode` is `no`: p. 1 schematic shows only the body diode, and p. 7 gives only standard TI "limited built-in ESD protection" boilerplate.
`source.csv` `address` uses the canonical redirect target `https://www.ti.com/lit/ds/symlink/csd17571q2.pdf` (fetched via `https://www.ti.com/lit/gpn/CSD17571Q2`).
