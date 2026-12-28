Datasheet SLVSE42B covers TPS27S100A (open-drain nFLT on pin 14) and TPS27S100B (analog current monitor IMON on pin 14); TPS27S100BPWPR/T are listed in source.csv without a `differs` key because load-switch has no pin-function item. Package Option Addendum is dated 10-Nov-2025; `.A` and `G4` plating variants omitted.
Thermal pad (EP, p3) states "Connect to device GND or leave floating", and Layout p27 ties it directly to board GND copper; marked `ground`.
Operating supply discrepancy: p1 Features says 3.5..40 V, p6 EC VIN(nom) says 4..40 V, p4 Section 6.3 Recommended Operating Conditions says 5..40 V (used per section 4). Abs max transient supply <400 ms is 48 V (p4).
nFLT absolute max current is -30..10 mA (p4); `max` uses 2 mA test current from V(FLT) max 0.4 V on p7.
No `rise_time` in seconds is tabulated; Section 6.7 (p9) gives slew rate `dV/dt(on)` and `dV/dt(off)` = 0.1..0.5 V/us at VIN=24V, Rload=24ohm.
Section 6.5 (p7) mislabels `V_ILIM(th)` = 1.233 V as `V_IMON(th)`. `limit_constant` = 2466 V (1.233 V * 2000 from Eq. 2/4, p17/p26); internal current limit during thermal shutdown I_ILIM(TSD) is 5 A typ (p6).
Section 6.5 (p7) prints `T(SD)` = 175 C, `T(SD,rst)` = 155 C (20 C gap), and `T(hys)` = 10 C typ.
ESD ratings (p4): ±5000 V HBM on IN/OUT/GND, ±4000 V HBM on other pins (lowest value 4000 V used); IEC 61000-4-2 contact/air ±16 kV on IN/OUT with Fig 35 external clamp.
PWP0014K land pattern (p39, 4229706/B 12/2023) is solder-mask-defined: copper pad under solder mask is `(3.4) x (5)` mm (Note 9, recorded per section 6); mask opening is `(2.6) x (2.59)` mm.
`ambient` uses POA p30 Op temp -40..125 C per section 4; Section 6.3/6.5 specify junction temperature TJ (-40..125 C rec, -40..150 C abs max).
