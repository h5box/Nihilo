Sec. 5.3 lists I_O as 9 mA labeled (DRV8432), an apparent misprint; amps (3A) uses p.1 continuous dual-bridge rating, and peak-amps (15A) uses Sec. 5.3 I_O_PULSE (p.1 says 2 x 6A peak; Sec. 5.1 lists 16A CBC / 20A latch transient peak).
Sec. 5.1 footnote (2): PVDD_X, OUT_X (70V), and BST_X (80V) are max transient spikes; absolute max DC voltages are lower and not printed. GND_X to GND and GND to AGND are -0.3V to 0.3V.
Sec. 5.2 prints only CDM (+/-1500V); no HBM ESD rating is given.
Thermal data differs between Sec. 5.4 (RthetaJA 24.5 C/W, RthetaJC(bot) 0.2 C/W, used) and Sec. 5.5 (RthetaJA 25 C/W, RthetaJC 1.1 C/W). Sec. 5.6 watts (5.0W) is based on the EVM board layout.
lockout_rise (9.8V) is the POR threshold from Sec. 6.3.2.4 text, whereas lockout_fall (8.5V) and lockout_hysteresis (0.8V) are GVDD_X UVP from Sec. 5.7 (8.5+0.8=9.3V vs 9.8V); no UVP is specified on PVDD.
No sleep mode: I_PVDD_X (0.7mA typ, 1mA max per half-bridge) is only given for reset mode. I_VDD is 9mA typ/12mA max (reset) and 10.5mA typ (50% duty); I_GVDD_X is 1.7mA typ/2.5mA max (reset) and 8mA typ (50% duty).
V_IH max is 3.6V for PWM_X/M1-M3 and 5.5V for nRESET_X. Table 6-2 gives OC thresholds from 22kohm (11.6A) to 36kohm (7.4A) without a formula. VREG is typed power-out (internal 3.3V regulator, not for external loads).
nFAULT/nOTW have internal 20-35kohm pullups to VREG and max 4mA from V_OL test current (abs max 9mA). OTSD/OCSD faults latch and need external reset >=1s after shutdown (p.11).
DRV8412DDW is Obsolete on p.31 addendum (5-Mar-2026); G4/.A/.B plating variants omitted. On p.36 land_below_across/along use copper under solder mask (5.2 x 14 mm); solder mask opening is 4.31 x 8.26 mm (Fig. 7-16 p.28 shows 4.3 x 8.3 mm).
