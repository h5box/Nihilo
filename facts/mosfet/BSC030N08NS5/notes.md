Obtained official Infineon Rev. 2.3 (2019-10-31) PDF via LCSC C501507; Table p1 prints BSC030N08NS5 without the ATMA1 packing suffix.
volts=80 V comes from Table 1 p1 (V(BR)DSS min is 80 V in Table 4 p4; Table 2 omits a VDS max row).
Table 2 p3 misprints "TC=25 C, RthJA=50K/W^1)" on the 22 A row; footnote 1 is the FR4 ambient board (40x40x1.5 mm, 6 cm2 Cu), so amps=22 A.
watts=2.5 W and theta-ja=50 C/W max are for the same 6 cm2 Cu FR4 board; case_amps=100 A (TC=25 C and 100 C; Ptot at TC=25 C is 139 W).
gate_threshold is measured at ID=95 uA; on_ohms second line is VGS=6 V, ID=25 A.
transconductance condition is |VDS|>2|ID|RDS(on)max at ID=50 A (no single VDS printed).
No hot RDS(on) table row (only Diagram 9 curve), ambient range, packing count, or gate diode is printed (gate_diode=no); RthJC top is 20 K/W max.
On p10 (Z8B00003332 rev 07), lead_length uses L=0.45..0.71 mm (drain stub M=0.45..0.69 mm). On p12 Fig 3, land_below_along and land_outer are not printed directly.
