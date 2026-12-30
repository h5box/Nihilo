Page 14 is a Mouser distributor wrapper (`pages` in source.csv is 14). Page 1 prints base code `BSC028N06NS`; full OPN `BSC028N06NSATMA1` (packing suffix) appears on p14.
No datasheet document number is printed (`Z8B00003332` on p10 is the PG-TDSON-8 package outline drawing number, Rev 07, 06.06.2019).
Table 2 (p3) omits VDS max rating; `volts` 60V is taken from Table 4 V(BR)DSS min (p4). Table 2 Ptot at TA=25C cites footnote 3) (Diagram 3) instead of 2) (6 cm2 FR4 PCB, still air); likely a misprint. `peak-amps` is ID,pulse = 528A at TC=25C.
Table 3 (p3) prints thermal resistances in K/W (numerically equal to C/W). `theta_jc` bottom is 0.9 typ / 1.5 max; top RthJC is 20 K/W max (unused).
Table 6 (p4) also prints Qg(sync) = 27/33/43 nC at VDS=0.1V, VGS=0 to 10V; `gate_charge` uses total Qg (31/37/49 nC, VDD=30V, ID=50A, VGS=0..10V).
Table 4 (p4) has no RDS(on) row above 100C (only Diagram 9 curve). Transconductance VDS condition is the formula `|VDS|>2|ID|RDS(on)max`.
Fig 1 (p10): `lead_length` uses `L` (0.45..0.71, leads 1-4); drain-side `M` is 0.45..0.69. `below_across` (`E2`) runs from pad bottom to tip of leads 5-8.
Fig 2 (p11) left is solder-mask-defined: printed dimensions (`0.5`, `0.925`, `0.6`, `0.8`, `4.455`) lie on mask-opening edges inside slightly larger undimensioned copper. Right drawing is stencil apertures (ignored). `land_outer` and `land_below_along` are unprinted.
