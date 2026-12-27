Only CASE 709AC (PDIP8 GW SMT lead bend) numbers are in source.csv: 6N137SM, 6N137SDM, plus 6N137SVM and 6N137SDVM (DIN EN/IEC 60747-5-5 option; differs left `-` as no family item changes). Excluded: cases 646CQ/646BW (6N137M, 6N137VM, 6N137TVM), 0.4" SMT case 709AD (6N137TSVM, 6N137TSR2VM), and Note 14 HCPL26xxM variants.
limits.csv `max` on VO uses abs max IO(avg) = 25mA (p4; IO(pk) = 50mA), not VOL test current IOL = 13mA (p5) or recommended IFH = 20.0mA (p4); `max` on A uses abs max IF(avg) = 50mA (p4). VE abs max is 5.5V, not to exceed VCC by more than 500mV (p4).
watts is `-` because p4 prints separate single-channel limits (PI = 100mW, PO = 85mW) with no combined total; p3 safety PS,OUTPUT = 300mW is failure-mode at duty factor <= 2.7%. No ESD rating is printed.
Temperature ranges differ: recommended TA is -40..85C (p4) and abs max TOPR is -40..100C (p4), while the p5 EMITTER/DETECTOR heading specifies TA = 0..70C (TRANSFER/SWITCHING uses -40..85C).
light_curve from Fig 3 (p7) has no TA label (presumed 25C) and reads ~1.39V at 10mA vs 1.45V typ in the p5 table.
light_threshold records IFT (3mA typ, 5mA max, p5); recommended IFH min is 6.3mA guard-banded for >=20% CTR degradation (Note 3, p4).
saturation records VOL (IF=5mA, IOL=13mA, p5) and dark_current records IOH (VO=5.5V, IF=250uA, p5).
delay_on is tPHL (LED on -> output low) and delay_off is tPLH (LED off -> output high); over -40..85C only max 100ns is printed (at 25C: tPHL 25/40/75ns, tPLH 20/40/75ns, p5).
supply_current records ICCL (first printed, 8/13mA, p5; ICCH is 6/10mA). Note p5 prints VE = 0.5V (low) for both single-channel ICCL and ICCH, contradicting the p2 truth table where VE = L forces output H.
working_voltage (VIORM = 890Vpeak, p3) and creepage (>=8.0mm, p3; clearance >=7.4mm) come from the DIN EN/IEC 60747-5-5 table. case.csv span is 10.30 max (p17 8.00 min is inner lead span, not tip-to-tip). Note p6 prints VI-I = 3000VDC for II-O (likely typo for VI-O).
