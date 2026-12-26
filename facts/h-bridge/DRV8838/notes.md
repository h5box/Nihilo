Combined datasheet for DRV8837 (IN1/IN2) and DRV8838 (PH/EN); only DRV8838DSGR is recorded (DRV8837*, .B, and G4 variants with identical NIPDAU finish and -40..85 C Op temp omitted).
Sec. 6.5 (p. 8) specifies rDS(on) only as combined HS + LS (280 mohm typ, 330 mohm max at VM = 5 V, VCC = 3 V, IO = 800 mA, TJ = 25 C), so high_ohms and low_ohms are -.
VIL (0.25..0.38 xVCC) and VIH (0.46..0.5 xVCC) are explicitly falling/rising thresholds (entered as input_fall/input_rise, not input_low/input_high).
nSLEEP has a distinct 55 kohm pulldown (IIH typ 60 uA at 3.3 V) vs. 100 kohm (IIH max 50 uA) on PH and EN.
No continuous or RMS output current is printed in Sec. 6.1/6.3 (amps left -); peak-amps is 1.8 A (Sec. 6.3).
Additional Sec. 6.5 currents not entered: IVM at 50 kHz PWM typ 0.8 mA / max 1.5 mA; IVCC no PWM typ 300 uA / max 500 uA, 50 kHz PWM typ 0.7 mA / max 1.5 mA; IVCCQ typ 5 nA / max 25 nA (p. 1 "120-nA max sleep" = IVMQ + IVCCQ).
Thermal pad is absent from Pin Functions table but ties to GND plane in Fig. 9-1 (p. 20), so EP is ground. VUVLO monitors VCC only (VM works down to 0 V). Table 7-4 (p. 16) lists TSD recovery as TJ < 150 C.
