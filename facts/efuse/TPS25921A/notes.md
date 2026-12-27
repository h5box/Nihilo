`source.csv` excludes TI `.A` and `G4` plating variants; Package Option Addendum is dated 10-Nov-2025 while SLVSCE1C is November 2015.
`amps`: `1.6A` comes from p1 features ("0.4 A to 1.6 A Adjustable Current Limit"); p25 mentions up to `1.5 A` and p5 lists `1.57 A` typ (`1.7 A` max) at `R(ILIM)=150kohm`. `ambient` `-40C..85C` comes from p32 "Op temp" since p4/p5 specify only `TJ` (`-40C..125C`).
`limits.csv`: `IN` has a `22 V` 10 ms transient rating (p3), not recorded in `absolute`. `SS` has a `5 mA` max sink rating (p3). `nFLT` `max` `100mA` is from p3 abs max (p6 `R(FLT)` is also tested at `I(FLT)=100mA`). `TJ` max in abs max is "Internally Limited", so `junction_most` is `-`.
`on_ohms`: p5 EC table gives `87 mohm` typ (`135 mohm` max over `-40C..125C`, `120 mohm` max over `-40C..85C`); p1 headline rounds typ to `90 mohm`.
`limit_constant`: `-` because `ILIMIT = 10.73e-3 * R(ILIM)[kohm] - 0.018 A` (p14), not `K/R`. `IOS` foldback current limit at `VIN-VOUT=12V` (p5) is omitted in favor of `ILIMIT` at `1 V`.
`fast_trip`: `-` because p5/p15 give formula `0.0142 * R(ILIM)[kohm] + 0.36 A` rather than a fixed number.
`retry_time`: `TPS25921ADR` uses first row `150 ms` at `VIN=12V` (`100 ms` at `VIN=4.5V` also on p6); `TPS25921LDR` latches off. `ENUV` fault-latch reset falling threshold is `0.5/0.61/0.8 V` (p5).
`slope_open`: `0.2/0.26/0.33 ms` from p6 table (`COUT=2.2uF`, `VOUT` to `11 V`); p14 text also states `~50 V/ms` when `SS` floats.
`reverse`: `diode` based on the single pass FET body diode drawn from `OUT` to `IN` in p1 and p12 diagrams; prose does not discuss reverse current. `lockout_fall` `4.03 V` is printed only in the p12 block diagram (not p5 EC table).
D0008A (SOIC-8) notes controlling dimensions are inches; bracketed mm values are copied directly.
