Contradiction: p.1 and Section 8.1 (p.10) state operating VBB 8 V to 36 V, while Section 6.3 Recommended Operating Conditions (p.5) specifies 8 V to 38 V (table used).
Section 6.1 (p.5) lists Output current +-2.8 A (no separate peak/continuous split in tables; p.1 text describes +-2.8 A as peak); it also lists VBB to OUTx 36 V and OUTx to SENSE 36 V (recorded as over-supply from SENSE), with no Abs Max voltage rows for CP1 or VPROPI.
DRV8801 has no VDD pin; Section 6.1 defines VDD as PHASE, ENABLE, MODE1, MODE2, nSLEEP, and nFAULT, so Section 6.3 VDD (0..5.5 V) is applied to those pins.
high_ohms/low_ohms are at TJ = 25 C (typ 0.48/0.35 ohm); Section 6.5 also gives TJ = 125 C (0.74/0.85 ohm source, 0.52/0.7 ohm sink).
supply_current uses the first IBB row (6 mA typ, fPWM < 50 kHz, p.6); charge pump on with outputs disabled is 3.2 mA typ.
VPROPI is an analog voltage output (VPROPI = 5 * VSENSE, DAGain = 5 V/V, p.6/12), not a current mirror (IPROPI) or VREF-based shunt gain; current trip is set by RSENSE to ground with VTRP = 500 mV (limit_constant).
Figure 8-2 (p.11) draws internal pulldown resistors on all five logic inputs (PHASE, ENABLE, MODE 1, MODE 2, nSLEEP), though Table 5-1 (p.4) mentions pulldown only on nSLEEP and no ohm values are printed; VIHys is 100/500/800 mV except nSLEEP (p.6).
wake_time (1 ms) is from Section 8.3.6 (p.12; Fig. 7-1 p.8 also notes ~200 us charge-pump power-on delay). Thermal warning TJW is 160 C (releases at 145 C, p.6); VBBNFR (nFAULT release) is 12/13.8 V (status-only, p.6/12-13).
