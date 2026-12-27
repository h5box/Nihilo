Section 6.4 Thermal Information (page 5) and Section 8.2.1 (page 13) are mislabeled LM5102; DGS column values (RthetaJA 165.3 C/W, RthetaJB 54.4 C/W) are taken for VSSOP-10. Section 6.5 (page 6) also lists thetaJA 40 C/W citing AN-1187 (LLP/WSON).
Pin Functions (page 3) includes EP (no electrical contact) for WSON (DPR), but the VSSOP-10 (DGS0010A, page 22) package of LM5106MM/NOPB and LM5106MMX/NOPB has no exposed pad.
Block diagrams (pages 1, 11) draw an internal bootstrap diode from VDD to HB and Section 9.1 (page 14) mentions bootstrap diode losses, while Figure 17 (page 12) shows an external diode; Electrical Characteristics has no bootstrap diode voltage (Section 8.2.1 lists VDH 1.1 V for LM5102 without IF).
Absolute maximum HB to HS is -0.3 V to 18 V (over-supply records 18V) and HO to VSS is HS - 0.3 V to HB + 0.3 V (over-supply records 0.3V above HB); footnote 3 allows HS negative transients down to VDD - 15 V.
dead_time and delay_on record the first printed line (RDT = 100kohm, page 6); RDT = 10kohm gives 86 ns dead-time typ and 85/115/160 ns turn-on delay (tLPLH/tHPLH).
Input thresholds VIL (0.8 min, 1.8 typ) and VIH (1.8 typ, 2.2 max) on page 5 are entered as input_fall and input_rise.
interlock is set to no: Table 7.4 (page 11) never drives LO and HO high together and RDT sets dead-time, but the datasheet does not explicitly promise shoot-through/interlock protection.
Page 18 lists LM5106MM/NOPB and LM5106MMX/NOPB in VSSOP (DGS); .A/.B plating variants and WSON (DPR) order numbers (LM5106SD/NOPB, LM5106SDX/NOPB) are omitted per rules.
