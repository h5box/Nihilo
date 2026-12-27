Package outline and land pattern are from AOS's separate drawing DFN5x6_8L_EP1_P_0.pdf (PO-00044 Rev I); pages are marked B1.
AON6512.pdf has no document number, order-number table, or packing quantity, so ambient and packing in source.csv are - (TJ/TSTG is -55..150 C).
VDS 100 ns spike rating is 36 V; IAS is 70 A and EAS (L=0.05 mH) is 123 mJ (p1).
amps (54 A) and watts (7.4 W) are steady-state at TA=25 C (1 in2, 2 oz Cu FR-4); TC=25 C ratings are ID=210 A (case_amps) and PD=118 W (p1).
theta-ja uses steady-state typical (40 C/W; max is 55 C/W); t<=10 s RthetaJA is 14 C/W typ / 17 C/W max (p1).
diode_voltage uses the first printed row (IS=1 A: 0.7 typ / 1 max V); IS=85 A is 0.87 typ / 1.3 max V (p2).
Body diode trr=22 ns and Qrr=58 nC at IF=20 A, dI/dt=500 A/us (p2).
pins.csv includes EP as the 9th pad (D, passive), matching pins 5-8 which merge into the exposed drain pad.
On DFN5x6_8L_EP1_P, L2 (drain tab projection) is 0.68 mm REF and L1 is 0..0.15 mm; land_length (0.65 mm) is for pads 1-4 (drain stubs overhang 0.55 mm beyond the 4.12 x 4.60 mm EP land).
