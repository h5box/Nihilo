Pin names follow Dual H-Bridge mode (Table 4-1, p5-6); DRV8262DDVR (DDV top-pad case, different pinout) and .A variants are omitted from source.csv.
Contradiction: p9 table gives MODE2 a 220 kohm internal pull-up (matching p19 float=PWM), while p28 Fig 6-17 lists MODE2 with a 200 kohm pull-down; p9 wins for MODE2.
IN1..IN4, OCPM, MODE1, nSLEEP pull-down (200 kohm) comes from p27 text/p28 Fig 6-17; p9 IIH 50 uA max excludes MODE2.
Typo on p11: IOCP parameter column reads DDW Package while test conditions read DDV Package (16/32 A); DDW values are on p10 (8 A dual, 16 A single).
amps, high_ohms, low_ohms, trip_current are Dual H-bridge (one bridge) DDW values; Single H-bridge parallels both bridges (10 A RMS, 25/30 mohm at 25C, 16 A IOCP).
peak-amps is - because p7 prints Internally Limited (p1 headline: 8 A peak dual / 16 A single DDW); Table 5-1 simulated DC current (2.5 A no-PWM / 2.2 A PWM, RthetaJA 23.3 C/W) assumes 85C TA, 16 cm2 Cu.
phase_forward=high holds in PH/EN mode (MODE2=0, IN2/IN4 as PH, Table 6-3 p20); off_time=7 us is the first setting (TOFF=0; others 16/24/32 us).
mirror_ratio=212 uA/A from p10 table (and p22 Eq. 3); p22 Fig 6-7 labels the mirror 200 uA/A. p7 Control pin voltage (-0.3..5.75 V) is applied to nFAULT (p7 lists only 0..10 mA current).
pwm_most=200 kHz (p40) and diode_voltage=1 V (p33, no if stated) appear only in Section 7 application text; transient OUTx is -3 V to VVM+3 V (<100 ns, p7); VCCUVLO is 2.8/2.9/3.05 V rising (p10).
land_below_across/along (p63) use the copper pad (5.2 x 14 mm, Note 9), not the solder-mask opening (3.8 x 8 mm); DECAY/TOFF are multi-level setting pins typed analog; EP ties to ground (p16, p42).
