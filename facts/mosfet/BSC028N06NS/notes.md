No Infineon document number is printed (document = -); Z8B00003332 Rev 07 (06.06.2019) on p. 10 is the PG-TDSON-8 package outline number. PDF is Rev. 2.5 (2020-09-21) from static.chipdip.ru; p. 14 is an appended Mouser distributor trailer confirming BSC028N06NSATMA1 = BSC028N06NS (no reel quantity printed, so packing = -).
Table 2 (p. 3) omits VDS; volts = 60 V is taken from Table 1 (p. 1) and matches V(BR)DSS min in Table 4 (p. 4).
Table 2 (p. 3) Ptot at TA = 25 C cites footnote 3 ("See Diagram 3") instead of footnote 2 (6 cm2 FR4 PCB, RthJA = 50 K/W). amps = 23 A and watts = 2.5 W are at TA = 25 C on that PCB; TC = 25 C ratings are 132 A (case_amps, updated in Rev. 2.5) and 83 W.
theta_jc uses RthJC, bottom (0.9 typ / 1.5 max K/W, Table 3 p. 3); Table 3 also lists RthJC, top = 20 K/W max.
on_ohms_hot is - (no high-temperature RDS(on) row in Table 4; curves only in Diagram 9 p. 8). case_amps_package and theta_jl are not printed (-).
transconductance condition is printed as |VDS|>2|ID|RDS(on)max, ID=50 A (numeric vds not stated, so vds=-). diode_current (100 A max) is at TC = 25 C.
gate_diode is no (no gate protection diode shown or mentioned on p. 1).
pins.csv has 9 entries (1-3=S, 4=G, 5-8=D, EP=D); case.csv pads = 9. lead_length uses L (0.45..0.71 mm, pins 1-4); drain-side M = 0.45..0.69 mm.
In Figure 2 (p. 11, copper pads), land_length (0.925) and land_width (0.5) are for pins 1-4, while pins 5-8 have 0.6 x 0.8 mm copper fingers merged into the 4.455 mm tall drain pad (land_below_across; pad width land_below_along is not printed). Centerline offsets printed are 3.325 mm (to drain pad top) and 2.863 mm (to pin 1-4 centers).
