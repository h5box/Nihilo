SLVSFW5D covers ESD2CAN24-Q1, ESD2CANFD24-Q1, and ESD2CANXL24-Q1; limits/values/case are for ESD2CAN24DBZRQ1 (DBZ / SOT-23-3).
The FD and XL DBZ variants also differ in capacitance (2.5/1.7 pF typ), pulse_power (133/90 W), IEC contact ESD (25/20 kV), and RDYN (0.45/0.57 ohm); DCK (SC-70) and .B plating rows are omitted from source.csv.
Bidirectional clamp: VRWM is -24 V to 24 V (recorded as 24V in standoff), VBRR is -35.5 V to -25.5 V at -10 mA (first line VBRF recorded in breakdown), and ILEAK is -50 nA to 50 nA (recorded without sign as typ 5 nA, max 50 nA).
Snapback TVS: VHold is 30 V typ (TLP, p.6), above the 24 V VRWM.
ISO 10605 (330 pF, 330 ohm) rating is ±27 kV contact and air-gap (revised down from ±30 kV in Rev D, p.5 and p.15); esd-contact records IEC 61000-4-2 (±30 kV).
Text vs table conflict: p.11 section 6.3.5 quotes RDYN 0.57 ohm or less (the XL value) instead of 0.35 ohm typ from Table 5.7 (p.6); section 6.3.8 also quotes FD/XL clamp values (38 V, 34 V, 1.5 A) that differ from Table 5.7 (37 V, 36 V, 2.5 A).
source.csv differs follows forms.md tvs tokens using the 8/20 us clamping voltage.
No steady power dissipation rating is given (only 8/20 us peak pulse power PPP = 210 W); capacitance_curve is not applicable (and Fig. 5-5 only plots 0 V to 2 V).
