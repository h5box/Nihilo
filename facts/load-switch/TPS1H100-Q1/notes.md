Part is Version B (`TPS1H100BQPWPRQ1`, pin 14 = `CS` analog); `TPS1H100AQPWPRQ1` (Version A, open-drain `ST`) also shares `HTSSOP-14` (`source.csv` `differs=-`; `.A` plating variants omitted).
`pins.csv` has 15 pads (EP labeled `15` on p.44); EP is `ground` (p.3: "Connect to device GND or leave floating"; p.37-38 Figs 50-51 tie EP to GND).
`limits.csv`: `VS` `absolute` is `-,-` (only transient `48 V` for `t<400 ms` load dump and `-18 V` for `t<60 s` reverse polarity are given, p.4); `OUT` is not in 6.1; `esd-hbm` uses lowest pin rating `4000 V` (`VS/OUT/GND` = `5000 V`).
`on_ohms` for `vin=5V..40V` uses `TJ=25 C` typ `80 mohm` and `TJ=150 C` max `166 mohm` (`TJ=25 C` max is `100 mohm`, p.6); `shutdown_current` (`5 uA`) and `leakage` (`3 uA`) use `TJ=125 C` (`0.5 uA` at `25 C`).
`Ioff,diag` = `1.2 mA` max (`DIAG_EN=5V`, p.6); `Ilim,tsd` = `5 A` typ (internal) or `50%` (external) during thermal cycling.
`limit_constant` = `2466 V` (`VCL,th=1.233 V * KCL=2000` from p.7 & Eq. 2 p.19); `limit_set` is `-` (no table; p.33 worked example `493.2 ohm -> 5 A`); `limit_delay` = `1 us` typ open-loop response (p.19).
`rise_time` is `-` (p.9 gives slew rate `dV/dtON` `0.1..0.5 V/us` only); `status_low` is `-` (`VST=0.4 V` at `2 mA` is Version A only, p.7); `status_delay` is `-` (`tol,off=600 us` typ is off-state open-load deglitch; p.8 CS settling `10..180 us`).
`enable_open` is `off` (inferred from active-high `IN` + `Rpd,in=500 kohm` internal pulldown on p.6; no explicit floating-pin sentence); `reverse=diode` (body diode `VF=0.7 V` typ conducts when `VOUT>VS+VF`, p.23).
`shutdown_release` = `155 C` (`TSD,rst`, clears fault/half-limit, p.7/p.23); `shutdown_hysteresis` = `10 C` (`Thys`, output auto-recovery).
`case.csv` `HTSSOP-14` (`PWP0014K`, p.44-45): `land_below_across`/`land_below_along` use copper `(3.4) x (5)` mm (solder mask opening is `(2.6) x (2.59)` mm); `land_outer`/`land_inner` not printed.
