Original release March 2023 (SLYS037A revised March 2024); Package Option Addendum on p31 dated 8-Nov-2025 lists TMAG6180EDGKRQ1.B, omitted per plating-variant rule. TI package code DGK / DGK0008A (VSSOP-8, no exposed pad).
Q0 and Q1 are open-drain digital Hall quadrant outputs (marked `open-drain` per forms.md s3); `max` is 1mA VOL test current (p5), though abs max IOUT is 10mA (p4).
AMR sine/cosine outputs alone have a 180 deg electrical period (2 cycles per 360 deg); Q0/Q1 Hall outputs extend unambiguous range to 360 deg (p11, p13).
`output_low`/`output_high` are `-` because p5 prints only VCM (50% VCC, 48-52%) and single-ended pk-pk Vout (62% VCC at 3.3V, 60% VCC at 5.5V); diagnostic bands are <10% and >90% VCC (p11).
`linearity` uses the first Table 5.6 line (ANG_ERR_DYN_SE, 3.3V, 1000rpm: 0.1 typ / 0.35 max deg); uncalibrated NOCAL_SE is 0.5/1.52 deg (3.3V), DYN_DE is 0.1/0.4 deg (3.3V) and 0.1/0.56 deg (5V; p1 headline says 5.5V).
`field` min 20mT is from Table 5.3 (p4); max 1T (1000mT) appears only on p1 features.
`startup_time` uses Table 5.5 (38 typ / 85 max us, p5), contradicting p1 headline (<40 us).
Analog bandwidth BW3dB_amr is 100 kHz (p6) and Hall tpd is 10 us (p5, p6); AGC update interval tagc_update is 1 s (p5). CDM ESD is +/-500V all pins, +/-750V corners (p4); capacitive load CL is 0.1-10 nF (p4).
`die_depth` is 0.24 +/- 0.065 mm to top surface of die/sensor box (Fig 6-2, p10).
Minor doc typo on p24/p25 Figs 7-2/7-3: footnotes (1) and (2) swap Rpd and Rpu labels.
