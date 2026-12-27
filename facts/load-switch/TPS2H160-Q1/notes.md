List has Version B (`TPS2H160BQPWPRQ1`); Version A (`TPS2H160AQPWPRQ1`, p33) has open-drain `nST1`/`nST2` instead of `nFAULT`/`SEL`/`CS` (no `load-switch` `differs` item covers this). `.A` plating variants skipped.
`VS` abs max lists only transients: `48 V` (`t < 400 ms`) and `-36 V` reverse polarity (`t < 60 s` with `1 kΩ || diode` GND network, p4), so `VS` `absolute` is `-,-`. `OUT1`/`OUT2` have no abs max rating printed.
p1 headline states `3.4 to 40 V` and `160-mΩ`, whereas tables give `4 to 40 V` (7.3, p5) and `155 mΩ` typ / `280 mΩ` max at `VVS >= 3.5 V` (7.5, p6).
`nFAULT` `max` uses `VOL(FAULT)` test current `2 mA` (p6); abs max is `-30` to `10 mA` (p4). `EP` is "Connect to device GND or leave floating" (p4); layout examples tie it to GND (p30-31).
`quiescent_current` (`I(op)`) is tested at `IOUTx = 0.5 A` (no no-load spec). `shutdown_current` (`I(off)`) uses `TJ = 125 °C` (`5 µA` max; `0.5 µA` max at `25 °C`, p6).
`limit_constant` (`2000 V`) is `VCL(th) (0.8 V) * K(CL) (2500)` from p7, Eq. 4 (p16), and Eq. 10 (p27); no `R(CL)` table exists (`limit_set` is `-`). `ICL(TSD) = 6.8 A` typ (internal) / `60%` (external) applies only during thermal shutdown (p6).
`limit_delay` uses p16 text "fast-trip response time is less than 1 µs, typically" (no table spec). `status_delay` uses `tCL(deg)` (`80..180 µs`, p6); `td(ol,off)` open-load deglitch is `400/600/800 µs` (p6).
`rise_time` is not printed in seconds; p7 gives slew rates `dV/dt(on) = 0.1/0.3/0.55 V/µs` and `dV/dt(off) = 0.1/0.35/0.55 V/µs`. `T(SD,rst) = 155 °C` typ clears fault status only (p21); output recovers at `T(SD) - T(hys)`.
`land_below_across`/`land_below_along` (`3.4 × 5 mm`) are the copper metal pad (Note 8, p38); the green solder-mask opening is `2.46 × 3.55 mm`.
Datasheet typos: p14 says "four channels" (dual-channel part); p16 "Diargam"; p15 "threashold"; p21 "thefrmal"; p2 "graqphic".
