`source.csv` keeps `SN74AHCT1G08DBVR` and `SN74AHCT1G08DBV3` (SNBI non-green reel 3000); `74AHCT1G08DBVRG4` (G4 plating variant) and DCK/DRL packages are omitted.
Abs max (p.4): continuous `IO` is `±25 mA`, `VCC`/`GND` current `±50 mA`, `IIK` `-20 mA`, `IOK` `±20 mA`; note 2 allows exceeding pin voltage ratings if clamp current limits are observed.
`VO` abs max is `-0.5 V` to `VCC + 0.5 V` (`over-supply` `0.5V` from `VCC`); `VI` is `-0.5..7 V` independent of `VCC` (so `above_supply=yes`, 3.3→5 V up-translation allowed).
Recommended `IOH`/`IOL` is `±8 mA` (`limits.csv` `max=8mA`); `Δt/Δv` max `20 ns/V`; unused inputs must be tied to `VCC` or `GND`.
`VOH`/`VOL` (`8 mA`) at 25 °C are `3.94 V` min / `0.36 V` max; `ICC` at 25 °C is `1 uA` max (`ΔICC` `1.35 mA` max); `II` at 25 °C is `±0.1 uA` max.
Delay in `values.csv` is at `CL=15 pF` (`-40..85 °C` max `7.1 ns`; `-40..125 °C` max `7.5 ns`); at `CL=50 pF` it is `5.5 ns` typ, `10 ns` max (`-40..125 °C`).
TI misprint on p.6 (`5.6`, `tPLH` `CL=50 pF`, 2nd row): test condition reads `Propagation delay, high to low transition` instead of `TA = -40°C to 85°C`.
TI misprint on p.1 and p.8: Boolean De Morgan form prints `Y = NOT(A + B)` (single bar over `A + B`) instead of `NOT(Ā + B̄)` (AND gate; Table 7-1 is correct).
ESD CDM is `±1000 V` (p.4); `Cpd` is `18 pF` typ at 5 V, 1 MHz (p.6); `RθJC(top)` `180.5 °C/W`, `RθJC(bot)` N/A (p.5).
DBV0005A drawing `4214839/J` (02/2024, p.17-18): lead thickness `0.08..0.22 mm`, standoff `0.00..0.15 mm`; `land_*` values are reference dimensions in parentheses.
