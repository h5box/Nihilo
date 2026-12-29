Original International Rectifier datasheet (March 5, 2015, 11 pages) hosted by Infineon with an added page 12 notice; no document number or revision code is printed.
No Op Temp or recommended operating conditions table is printed; `source.csv` `ambient` is `-`, and `limits.csv` `junction` is `-55C..175C` from Absolute Maximum Rating (p. 2).
`volts` (60V) is taken from `V(BR)DSS` min in the Static table (p. 2) because Absolute Maximum Rating does not list a separate `VDS` row; p. 1 also prints `VDSS 60V`.
`amps` and `watts` are `-` because the datasheet gives only `TC = 25C` values (`ID = 338A` silicon-limited / `240A` wire-bond-limited, `PD = 375W`), not `TA = 25C`.
`theta-ja` (40 C/W max, no typ) is for a 1" square FR-4 or G-10 PCB (note 10, p. 2).
`diode_current` is 338A per the table; note 1 states the bond-wire current limit is 240A.
No `on_ohms` line above 100C is printed in any table (`on_ohms_hot` is `-`; Fig 6 gives only a normalized curve).
D2Pak-7Pin outline (p. 9) has 6 full leads (1=G, 2/3/5/6/7=S) and a short stub at position 4 (`L2 <= 1.78 mm`) tied to the back tab marked 4 (`EP`, D), giving 7 pads; controlling dimensions are inches.
Package outline lists `E1`/`D1` for the back thermal pad and `L1` for the exposed top tab length, with no separate width dimension for the top tab; `lead_width` uses `b` (plated, 0.51..0.99 mm; base metal `b1` is 0.51..0.89 mm).
No land pattern is printed in this datasheet (note 10 points to AN-994), so all `land_*` items are `-`.
