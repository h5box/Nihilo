No document number or date printed; footer is Rev.1.0 (site link title `DSE-CN3791.pdf`).
Pins: `BAT` is `analog` (sensing only; external PMOS carries charge current); `DRV` is `passive` (gate drive); `VG` is `power-out` (internal regulator).
Overbars appear on p3 for `nCHRG` and `nDONE` (p1 omits both; p2 omits the bar on `DONE`).
Abs max p3 prints `Voltage from VG to VCC: -8V to VCC+0.3V` (likely meant `0.3V` or VG-to-GND `VCC+0.3V`); recorded `over-supply` `VG` `0.3V` from `VCC` (low `-8V` relative to `VCC` has no field).
`charge_voltage` p4 table prints `4.158`/`4.2`/`4.247` V, while p1 text claims `4.2V ±1%` (`4.242` V max).
`slow_current` copied as `17.5%` from p5 text; p4 table gives trickle sense voltage `VCS` `10`/`21`/`36` mV (ratio not computed).
`supply_current` uses p4 `IVCC` (`No switching`, `0.7`/`1.0`/`1.3` mA); no termination `IVCC` is given (`IBAT1` into BAT pin at termination is `10`/`15` uA, `VBAT=3.7V`).
`battery_drain` uses p4 `IBAT2` (`Sleep mode, VBAT=3.7V`, max `15` uA); p9 text estimates ~`9` uA into BAT/CSP plus ~`21` uA backflow to VCC without D1 at `VBAT=4.2V`.
`status_low` is `-`: p4 prints sink current `7`/`12`/`18` mA at fixed `V=1V` instead of VOL (`limits.csv` `max` uses `7mA` min per forms.md s4). `lockout_rise` uses p4 `VUVLO` (no separate falling/hysteresis; p5 starts rising above `VUVLO`, p6 holds off below `3.8V`).
Caps p8 are parallel sets (input: electrolytic + `1..10uF` ceramic + `47nF..1uF` HF; output: `10uF` electrolytic + `1..10uF` ceramic), left `-`. p12 gives `e=1.000mm (BSC)`, no land pattern; Fig 2 p6 misprints `FB pin`; p5 `Ns` misprints `ns` and `MPPT > 1.23V`.
