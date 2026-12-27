No document number is printed; source file is `EN_3257_CR_DFF.pdf`, Edition 2026 Jul. 28.
Stall current (`stall_current`, `peak-amps`) is not printed in this datasheet and was left `-` (not computed from `UN/R`).
`eta_max` (80% for 024CR, 79% for 012CR) is motor efficiency, not gear efficiency (`gear_efficiency` is `-`).
`shaft_diameter` uses the page 1 table (`5 mm`); page 2 drawing gives `ø5 -0.006/-0.010` (`4.990..4.994 mm`) for both shafts.
`shaft_length` uses the front mounting-face-to-tip dimension (`13 ±0.3 mm`), comprising `3 ±0.15 mm` pilot/collar plus `10 ±0.3 mm` exposed ø5 mm shaft; the rear second shaft is `9 ±0.4 mm` (`3.4 +0.2/-0.3 mm` collar).
Rated values assume 22 °C ambient and nominal voltage with `Rth2p` reduced by 50%; max winding temperature is 155 °C, max speed `nmax` 7000 rpm.
Thermal resistances: `Rth1` 3.4 K/W, `Rth2p` 9.8 K/W (plastic flange), `Rth2m` 1.5 K/W (metal flange); friction torque `MR` 4.9 mNm; slope 10.6 min^-1/mNm.
`pins.csv` maps pad 1 (`M1`) to `+` and pad 2 (`M2`) to `-` (2.8 x 0.5 mm Faston tabs, 7 mm blade, 11.6 ±0.5 mm protrusion, 21 mm spacing; `case.csv` treats the cylinder standing upright on the rear terminal face).
Option `U` replaces Faston tabs with 160 mm PTFE single leads (red + / black -); option `158` removes the second rear shaft end (`3257G012CR-158` shown as designation example on p. 2, omitted from `source.csv`).
`3257G018CR`, `3257G036CR`, and `3257G048CR` appear as split columns (`3257 G` + `018 CR`, etc.) on p. 1 and are listed after the two assigned numbers in `source.csv`.
