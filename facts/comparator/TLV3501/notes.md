TI SBOS321E (Rev. E, April 2016; Package Option Addendum dated 10-Nov-2025) covers TLV3501 and TLV3502; only SOT-23 (DBV) orderables `TLV3501AIDBVR` (3000/reel) and `TLV3501AIDBVT` (250/reel) are entered (omitting `.A`/`G4` duplicates, SOIC D, and TLV3502).
Pin 2 is named `V-` (p. 3), so its kind is `power-in`; push-pull `OUT` is `analog` per op-amp/comparator rules; `SHDN` (active-high shutdown, connect to V- when unused, p. 11) is `input`.
Abs max `amps` uses `Output short circuit` = 74 mA (p. 4, footnote 3: short to ground, one comparator per package). Signal input terminals are rated `(V-)-0.3 V` to `(V+)+0.3 V` with ±10 mA current limit; recorded `over-supply` 0.3 V from `V+`.
Recommended operating conditions (p. 4) give `SHDN` thresholds relative to `V+`: `VIL` (enabled) ≤ `V+ - 1.7 V`, `VIH` (disabled) ≥ `V+ - 0.9 V` (so `operating` row for `SHDN` is `-,-`).
Typo in EC table (p. 5) under POWER SUPPLY "Operating voltage range": "Higher end" is printed as `2.2 V` and "Lower end" as `5.5 V` (swapped). Also p. 12 application text cites offset voltage `±5 mV`, whereas EC table (p. 5) specifies `±6.5 mV` max.
`delay_falling` and `delay_rising` share the single `T(pd)` spec (p. 6) and combine 25 °C TYP with full-temp (-40..125 °C) MAX: `4.5/7 ns` at `overdrive=20mV` (25 °C max 6.4 ns) and `7.5/12 ns` at `overdrive=5mV` (25 °C max 10 ns).
`supply_current` is 3.2/5 mA at `VS=5V, VO=High` (p. 5); TLV3501 is a single comparator, so `supply_current_of=all` (equivalent to `one`).
Thermal info (p. 4, TLV3501 DBV 6-pin): `RθJA=192.2 °C/W`, `RθJB=37.1 °C/W` (not `ψJB=36.7`), `RθJC(bot)` is `—`. ESD (p. 4): HBM ±3000 V, CDM ±500 V.
Package outline `DBV0006A` (`4214840/G`, 08/2024, p. 30) is in mm; land pattern (p. 31) has no explicit `land_outer` or `land_inner`.
