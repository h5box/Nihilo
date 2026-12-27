P-channel MOSFET: all voltages and currents written without sign (`forms.md` s1.9), with `least` = smaller magnitude (`VGS(th)` 0.55-1.10 V, p3).
`DQK` (`WSON-6`) has two unequal exposed thermal pads (`p1, p13-14`): `EP1` (`S`, chamfered, `1.00±0.10` x `0.95±0.10` mm, in `case.csv`) and `EP2` (`D`, `0.75±0.10` x `0.30±0.10` mm, `0.20` mm from edge, offsets `0.47`/`0.28` mm).
`p1` Abs Max lists `RθJA = 43 C/W` (1 in2 Cu, matches `PD = 2.9 W`), while `p4` Thermal Information gives `MAX 55 C/W` (1 in2 Cu, used for `theta-ja`) and `215 C/W` (min pad); `p5` Fig 4-1 states `Typical RthJA = 170 C/W`.
`p1` lists `ID` `(Package Limit)` = `20 A` (used for `case_amps_package`; Fig 4-11 confirms flat ceiling vs `TC`) and `TA=25 C` `ID` = `9.6 A` (`amps`); no separate silicon-only `case_amps` is given.
`IDM` on `p1` references footnote `(2)`, which is omitted below the Abs Max table.
`on_ohms_hot` is `-`: no table row above 100 C is printed (only `TC=125 C` curves in Fig 4-7/4-8, p6).
`p13-14` (`4210192/B`, `4210857/A`) use decimal commas (`2,10` -> `2.10`) and omit any dimensioned PCB land pattern (`p4` layout has no dimensions); all `land_*` are `-`.
`p9` addendum includes `.B` and `G4.B` plating variants, omitted per `forms.md` s2; `CSD25310Q2` (3000/reel) and `CSD25310Q2T` (250/reel) are included.
`p1` Product Summary repeats `p3` typical values (`RDS(on)` 59.0/27.0/19.9 mohm, `Qg` 3.6 nC, `Qgd` 0.5 nC, `VGS(th)` 0.85 V).
