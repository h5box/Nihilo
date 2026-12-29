TI SNVSAN3F (August 2017 – Revised November 2020, Package Option Addendum 29-Jun-2021, Materials 2-Oct-2022), from Aegis Components mirror.
LMR33630ADDAR is the "A" (400 kHz, adjustable) option in 8-pin HSOIC PowerPAD (DDA); B=1400 kHz, C=2100 kHz (RNX VQFN-12 variants omitted).
Front-page RDS(ON) (75/50 mOhm) and tON-MIN (68 ns) are for RNX; DDA package values from Section 7.5/7.6 (p7) are 95/160 mOhm (HS), 66/110 mOhm (LS), tON-MIN 75/108 ns, tOFF-MIN 50/85 ns.
Abs max SW <100 ns transients: -3.5 to 38 V; AGND to PGND: -0.3 to 0.3 V; BOOT to SW: -0.3 to 5.5 V; ESD CDM ±750 V. TJ > 125 C degrades lifetime (footnote 3, p5).
Table 7.4 RθJA (42.9 C/W) is simulated on a 4-layer JEDEC board (comparison only, footnote 2, p6). RθJC(top)=54 C/W, ψJT=4.3 C/W, ψJB=13.8 C/W.
EN has VEN-HYS = 100 mV typ below VEN-H (1.231 V typ), plus LDO standby thresholds VEN-VCC-H = 1 V max and VEN-VCC-L = 0.3 V min (p6). UVLO (p14) monitors VCC (3.7 V rise / 3 V fall typ).
Section 7.7 ISUPPLY = 25 uA typ (in regulation, RFBT=1 MOhm); IQ in Table 7.5 is 24 uA typ / 34 uA max. PG Table 7.5 lists 92/94/97% (rise) and 90/92/95% (fall); Fig 8-2 (p12) labels 95%/93%.
Table 9-2 (p19, 400 kHz, 3.3 V): L=6.8 uH, COUT=4×22 uF (88 uF), CIN=10 uF plus 220 nF HF bypass (CHF), CBOOT=100 nF (≥10 V), CVCC=1 uF (16 V).
DDA0008J land pattern (p52) uses solder-mask-defined exposed pad: copper pad is 2.95×4.9 mm (Note 9, dashed metal), solder mask opening is 2.6×3.1 mm, with 6× Ø0.2 mm thermal vias; stencil p53 is not used.
