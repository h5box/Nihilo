`source.csv` lists SOT-23-5 (DBV) and SOIC-8 (D) order numbers only, excluding SC70-5 (DCK), VSSOP-8 (DGK), DSBGA-8 (YZD), TSSOP-14 (PW), and TI `.A`/`.B`/`G4` plating variants; Package Option Addendum is dated 11-Dec-2026 while SBOS406G is December 2015.
`ambient` vs `Op temp`: Recommended Operating Conditions (p6) and Electrical Characteristics (p9) give operating TA `-40C..150C`, while Specified range (p9), p1, and Package Option Addendum Op temp (p26-27) give `-40C..125C`.
`operating` supply: p6 gives `2.2V..5.5V` (`+-1.1V..+-2.75V`); p9 also lists "Operating voltage range" `2 to 5.5 V` below "Specified voltage range" `2.2 to 5.5 V`.
`limits.csv`: signal inputs are rated `(V-) - 0.5V` to `(V+) + 0.5V` (current-limited to +-10 mA beyond 0.5 V); `over-supply` records only the `+0.5V` above `V+` side. Output short-circuit is "Continuous" (one amplifier per package, no mA rating), so `amps` is `-`.
`offset_drift`: rule 6 takes typical `0.26 uV/C` from the first printed row (`-40C..85C`, max `1 uV/C`) and max `2 uV/C` from the widest range (`-40C..125C`, typ `0.32 uV/C`).
`common_high`: `VCM` (p8) goes to `(V+) + 0.1V`, whereas CMRR (p8) is specified for `(V-) < VCM < (V+) - 1.3V` and low offset (p15) holds up to `(V+) - 1V`.
`swing_low` and `swing_high`: taken from non-DSBGA rows (`SC70-5, SOT23-5, SO-8, VSSOP-8, and TSSOP-14`) at 25C for typical and `-40C..125C` for max; p9 gives one symmetric "Voltage output swing from rail" entry for both rails.
`supply_current`: `760 uA` typ at 25C and `1 mA` (`1000 uA`) max over `-40C..125C` (`950 uA` max at 25C).
`load_capacitance`: `250 pF` max comes from Section 7.3.3 text (p15); the p9 table says "See Typical Characteristics".
D0008A notes inches control; bracketed mm values are copied. `counts_from` omits spaces in `+IN A` etc. and pairs `+IN/-IN` (`+INA/-INA`, `+INB/-INB`, matching the one table row) because `facts.py:290` `.strip("-")` drops leading `-`.
