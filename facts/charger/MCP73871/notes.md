`source.csv`: document `DS20002090F`, revision `F`, date `February 2022` (p31). Full example OPNs on p33 are listed; `differs` notes `charge_voltage` and `timer=0s` (disabled); LBO option (`A`=disabled, `C`=3.1V) is not a charger item. Packing quantities are not given on p33 (blank=tube/tray, T=tape & reel).
`limits.csv`: `theta-ja` is 50 C/W typ (p8, 4-layer JC51-7 standard board). `max` for open-drain status pins is 4 mA (VOL test current, p6; ISINK max 35 mA). AMR p4 lists `VDD = VIN or VBAT` for over-supply (+0.3V); `counts_from` uses `IN`.
`values.csv`: `slow_current` is 7.5/10/12.5% at `rset=1kohm..10kohm` (p5). `end_current` first row is `PROG3=10kohm` (75/100/125 mA); second row is `PROG3=100kohm` (7.5/10/12.5 mA).
`again_threshold` p5 is printed as `VREG - 0.21V / 0.15V / 0.09V` (recorded as 0.09/0.15/0.21 V below VREG). `lockout_rise`/`lockout_fall` are formulas of `VREG` (left `-`; for 2CC 4.20V they correspond to 4.25/4.35/4.45V and 4.13/4.27/4.37V).
`timer` for `2CC` (6 h option, p33) is 5.4/6.0/6.6 h on p8, converted to 19440/21600/23760 s.
`standby_current` uses `Charge Complete` (260/350 uA, p4); `Standby` is 180/300 uA and `Shutdown` is 28/50 uA.
`theta_jc_bottom` is 8 C/W typ (p8 prints `θJC` without side; qualifies per forms.md §9 because ML has an exposed bottom pad). `junction_most` is `-` because AMR p4 says "Internally Limited" (p8 operating TJ max is 125 C).
`enable_open` is `-` (p14/p16 warn not to float CE). `input_capacitor`: 4.7 uF min (p14), 10 uF typical circuit (p2/p23).
`case.csv` land pattern p29: `C1`/`C2` = 4.00 NOM (`land_centres`); `X1`=0.30, `Y1`=0.80, `X2`=2.80, `Y2`=2.80 are all in the MAX column (`most`).
