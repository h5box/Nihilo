Obtained official Infineon Rev. 2.4 (2020-03-13) PDF via LCSC C501508; Table p1 prints BSC010N04LS without the ATMA1 packing suffix.
volts=40 V comes from Table 1 p1 (V(BR)DSS min is 40 V in Table 4 p4; Table 2 omits a VDS max row).
amps=38 A, watts=2.5 W, and theta-ja=50 C/W max are for 6 cm2 copper on 40x40x1.5 mm FR4 (vertical in still air, p3 Note 2).
case_amps=281 A is at VGS=10 V, TC=25 C (VGS=4.5 V gives 247 A; Ptot at TC=25 C is 139 W); RthJC top is 20 K/W max.
transconductance condition is |VDS|>2|ID|RDS(on)max at ID=50 A (no single VDS printed).
No hot RDS(on) table row (only Diagram 9 curve), ambient range, packing count, or gate diode is printed (gate_diode=no).
On p10 (Z8B000193699 rev 03), lead_length uses source/gate L=0.69..0.90 mm (drain stub M=0.45..0.69 mm).
On p11 Fig 2 copper view, pins 1-3 (S) share a fused 3.2x1.1 mm pad; land_outer is shown as 2 x 3.325 mm (6.65 mm not printed directly).
