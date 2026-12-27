Datasheet is Rev. 2.1 (2013-01-18) from LCSC C148250; `ATMA1` packing suffix and reel quantity are not printed in this document (base type `BSC028N06NS` only).
`limits.csv` `volts` = 60 V from p.1 Product Summary (`VDS`); p.1-2 Maximum Ratings omits a `VDS` row (p.2 Static Characteristics also gives `V(BR)DSS` min 60 V).
Apparent datasheet misprint on p.1: `ID` = 23 A row states `TC=25 C, RthJA=50K/W 2)` (meant `TA=25 C`, matching p.2 `Ptot` = 2.5 W at `TA=25 C, RthJA=50 K/W 3)`).
p.2 `Ptot` footnote `3)` appears to refer to p.1 footnote `2)` (6 cm2 FR4 PCB, 1 layer, 70 um Cu, vertical in still air).
`gate_charge` uses `Qg` (31/37/49 nC at `VDD=30V, ID=50A, VGS=0..10V`); `Qg(sync)` at `VDS=0.1V` is 27/33/43 nC.
`pins.csv` has 9 pads (1-3 `S`, 4 `G`, 5-8 `D`, `EP` = `D`); p.8 drawing table lists `N=8` leads (excluding exposed drain pad).
`case.csv`: p.8 package drawing carries embedded doc no. `Z8B00003332` rev `03` (`08-03-2007`); `land_pitch` and `land_inner` are `-` (not printed directly).
`theta_jc` uses bottom (`1.5 K/W` max); top is `20 K/W` max.
