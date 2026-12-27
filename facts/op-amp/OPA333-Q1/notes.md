Rev `A` (`SBOS522A`), header reads `JUNE 2010–REVISED NOVEMBER 2019`; Package Option Addendum dated `10-Nov-2025` (p. 20), drawing `DBV0005A` `4214839/K 08/2024` (pp. 24–25).
`OPA333AQDBVRQ1.A`, `OPA333AQDBVRQ1G4`, and `OPA333AQDBVRQ1G4.A` on p. 20 differ only in lead finish (`NIPDAU`/`SN`) and are excluded per `forms.md` §2.
Negative supply is `V–` (`power-in`); supply limits (`7 V`, `1.8–5.5 V`) sit on `V+`, leaving `V-` as `- -`. `counts_from` uses `pin=+IN/-IN` so `facts.py:293` `.strip("-")` does not strip `-IN`; exact names `+IN`/`-IN` kept.
Abs max table (§6.1, p. 4) lists `Output short circuit: Continuous` (no `amps` rating); Note 2 says inputs swinging >0.3 V beyond supply rails should be current-limited to `≤10 mA`. §6.5 gives `ISC = ±5 mA` typ.
`VOS` has no over-temperature row (`offset_hot` is `-`). `IB` over `-40..125 °C` is `±200 pA` typ (25 °C row `70/200 pA` used for `bias_current`).
Per rule 1.6c, `swing_low`/`swing_high` (`rl=10kohm`) and `supply_current` combine 25 °C `typical` (`30 mV`, `17 µA`) with `-40..125 °C` `most` (`85 mV`, `30 µA`); 25 °C max values are `50 mV` and `25 µA`.
`output_ohms` (`2 kΩ` typ, p. 5) is specified at `f = 350 kHz, IO = 0 A`.
`CL` in §6.5 says `See Typical Characteristics`; Fig. 15 (p. 8) shows small-signal overshoot vs `CL` (10–1000 pF) with no stated max limit, so `load_capacitance` is `-`.
No `watts` rating or thermal shutdown. `RθJC(bot)` is `N/A` (p. 4); `RθJC(top) = 97.5 °C/W`. `Tstg = -65..150 °C`; `TJ` has only max `150 °C`.
`DBV0005A` (p. 24) shows a reference support-pin stub `(0.1) × (0.15)` (Note 5), not a pad. Land pattern `centres = 2.6`, pad `1.1 × 0.6`, pitch `0.95` mm (p. 25, all reference).
