TPS259240DRCR is latched and TPS259241DRCR is auto-retry (`after_fault`, `retry_time` use `part` column in `values.csv`); `.A`, `G4`, `G4.A` variants on p.28 omitted per rule.
`BFET` (pad 9) assigned `passive` per "outputs to a motor or to a gate" (charges external blocking NFET gate at 2 uA, discharges via 26 ohm).
`OUT` abs max is `VIN + 0.3 V` (`over-supply`, `counts_from` `VIN`). Transient-only abs max omitted: `VIN` 22 V (10 ms), `OUT` -1.2 V (< 1 us). No `T_J` abs max or `watts` rating printed.
`on_ohms` combines `TJ=25C` (min 21, typ 28 mohm; 25C max is 37 mohm) and `TJ=125C` (max 48 mohm; 125C min blank).
`limit_constant` is `-`: Eq. 3 is linear `I_OL = 0.7 + 3e-5 * R_ILIM`, not `K / R`. `limit_set` lists only the four `I_OL` rows (p.5, `VVIN-OUT=1V`, within 10..162 kohm recommended on p.4); `I_OL-R-Short` (`RILIM=0 ohm`, 0.84 A, UL60950 single-point-failure test, fn 1, no `VVIN-OUT` stated) and `I_SCL` (`VVIN-OUT=12V`) are omitted.
`lockout_hysteresis` is `-` because p.5 prints `5%` (not V). `lockout_fall` 4.08 V is from p.13 block diagram (~5%); p.18 Eq. 6 contradicts with 4% (4.1 V `V_PFAIL`, closer to EN/UVLO hysteresis).
`reverse` is `diode`: internal FET body diode conducts if `OUT > VIN`; reverse blocking needs an external NFET driven by `BFET`.
P.13 block diagram differs slightly from EC tables (p.5-6): `GAIN_dVdT` 4.8x vs 4.85 V/V, `R_BFETdisch` 22 vs 26 ohm, `R_dVdT_disch` 80 vs 73 ohm.
`land_below_along` is 2.4 mm for the pad 11 main rectangle; p.34 also shows 0.5 mm wide vertical extensions spanning 3.4 mm overall. `land_outer`/`land_inner` not printed.
