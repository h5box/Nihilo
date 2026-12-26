DRV8212DRLR (SOT-563, DRL) omitted as a different package; DRV8212DSGR.A omitted (.A suffix).
Sec. 7.5 header (p. 6-7) prints 1.65 V <= VVCC <= 11 V, contradicting Sec. 7.3 (1.65..5.5 V) and Abs Max (5.75 V); literal header copied as vcc=1.65V..11V for IN1/PH, IN2/EN, and MODE.
both_ohms (280 mohm) is printed in Table 5-1 (p. 3) and p. 1 as HS+LS combined; Table 7.5 (p. 6) gives RDS(on)_HS and RDS(on)_LS separately (140 mohm typ at TJ = 27 C, VVM = 5 V, VCC = 3.3 V).
Abs max OUTx limits are -VSD to VVM+VSD (formulas referencing body diode VSD = 1 V typ at -1.5 A), so left - in limits.csv.
No continuous or RMS output current is printed in Sec. 7.1/7.3 (amps left -); peak-amps is 4 A (Sec. 7.3).
DSG UVLO monitors VCC (allowing VM down to 0 V). MODE is tri-level (Hi-Z window 0.60..0.675 xVCC) with RTPD 1 Mohm (sleep) / 130 kohm (active) to GND and RTPU 75 kohm to VCC (floating selects half-bridge mode; input_pull left -).
Additional Sec. 7.5 DSG currents not entered: IVCC typ 0.21 mA / max 11 mA; IVMQ_UV (VCC < 0.35 V) typ 2 nA / max 89 nA; IVCCQ max 2.5 nA; IVCCQ_UV max 35 nA.
