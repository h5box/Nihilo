MT6501CT-ADD (SOP-8) comes in either tube 100 or reel 3000 (p.3); tube 100 is listed first. MT6501GT-ADD (p.4) is TSSOP-16 and omitted.
OUT (pin 5) is multiplexed analog output, NMOS open-drain PWM output (12-bit; 977/488/244/122 Hz, p.10), and OWI single-wire interface; internal pull-up is ~20 kohm (p.16).
SDAT/T2 (pin 6) is NMOS open-drain requiring an external pull-up (p.14). CSN/T0, SWO/T1, T3 are typed digital I/O (p.3); max GPIO current 5 mA comes from GPIO_VOL/VOH (p.6; PWM_VOL test current is 10 mA).
Absolute max output current on p.5 is -30 to 30 mA (storage temp -40 to 150 C; no junction temp limit printed). amps=15 mA is recommended operating IOUT (-15 to 15 mA, p.6).
Power-up transient peak supply current IDD_PU is 60 mA max for SOP-8 (p.6). Ensure supply can deliver it (noted on pp.14-17).
output_low/output_high hold analog saturation VSAT_LO (2% typ, 4% max) and VSAT_HI (95% min, 97% typ); programmable CLAMP_LO >= 2% and CLAMP_HIGH <= 98% (p.6).
INL temperature drift INL_TD is ±0.5 deg (-40 to 150 C, p.7); DAC_NOI is 0.03% VDD rms (p.7).
Sensing center is offset from the SOP-8 body corner (X=1.97..2.27 mm, Y=1.34..1.70 mm, pp.3 and 20). die_depth Z is 0.42..0.62 mm below package top (p.20).
Recommended magnet on p.8: diametrically magnetized cylinder, D>=8.0 mm, thickness>=2.5 mm, max speed 300 rpm.
No PCB land pattern or thermal resistances (theta-ja/jb/jc) are printed in this document.
