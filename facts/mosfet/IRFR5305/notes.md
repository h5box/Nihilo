Original International Rectifier datasheet PD-95025A (12/13/04, 11 pages) hosted by Infineon with an added page 12 notice; covers both IRFR5305PbF (D-Pak) and IRFU5305PbF (I-Pak, excluded as a different case).
P-channel part: all voltages and currents are recorded without negative signs (per forms.md rule 1.9); temperatures retain their signs (`-55C..175C`).
`IRFR5305TRPBF` is not printed as a complete part number (only base `IRFR5305PbF` and tape/reel diagram on p. 10 without reel quantity), so `packing` is `-`.
`volts` (55V) is taken from `V(BR)DSS` min on p. 2 (no separate `VDS` row in AMR; p. 1 prints `VDSS = -55V`).
`amps` and `watts` are `-` because AMR gives only `TC = 25C` values (`ID = -31A`, `PD = 110W`); p. 1 text mentions up to 1.5 W in typical surface mount applications.
`theta-ja` uses PCB-mount 50 C/W max (1" sq FR-4/G-10 PCB, p. 1 note *) rather than typical socket mount 110 C/W max (note **).
No `on_ohms` table row above 100C is printed (`on_ohms_hot` is `-`); note 6 says several dynamic/diode parameters use IRF5305 data and test conditions.
D-Pak (TO-252AA, p. 8) lead assignments list 1=Gate, 2=Drain (short cut stub, not touching the seating plane), 3=Source, 4=Drain (back thermal pad/tab, `EP`); thus 3 pads (`1, 3, EP`).
Two apparent mm misprints exist in the p. 8 table (not used in `case.csv`): `c2` min is printed `.046` (inch `.018`, i.e. 0.46 mm) and `L2` is printed `0.051 BSC` (inch `.020 BSC`, i.e. 0.51 mm).
No land pattern is printed in this datasheet (note * points to AN-994), so all `land_*` items are `-`.
