Half-bridge power block (two symmetric N-ch NexFETs: HS VIN/GH/SH/VSW, LS VSW/GL/PGND) in DualCool VSON-CLIP-22 (DMM0022A / LSON-CLIP / SON 5x6); excluded `.B` plating variants (p20).
Top exposed heat slug is PGND (added Rev D, p1) for optional top heatsink (not a PCB pad); bottom exposed thermal pad 27 is VIN (written `EP`).
PGND (LS source, often connected via shunt Rcs to GND, p10/p15) and VIN (HS drain) are marked `passive` per mosfet §10; NC pads 21 and 23-26 are `no-connect`.
`amps` is `-` (no continuous ID at TA=25C or TC=25C in §4.1); §4.2 gives IOUT max 40A RMS motor winding current at TJ=25C (Table 5-1: 56A FET RMS, p12).
`watts` copied as `12W` from §4.1 (p3), though §4.1 header says TJ=25C (not TA=25C) with no TC/heatsink qualifier (12W x 50C/W exceeds TJmax).
`junction` is `-,125C` from §4.2 Recommended Operating Conditions (no min printed); §4.1 Abs Max TJ/Tstg and p20 Op temp are -55C..150C.
`theta-ja` uses max Cu `50C/W` (1in2, 2oz Cu, p3-p5); min Cu is 125C/W. `theta_jc` uses bottom VIN pad `1.1C/W` (p4); top of package is 2.1C/W.
No >100C RDS(on) table row (`on_ohms_hot=-`; curves Fig 4-13/4-14, p8); no table plateau (Qg(th)=6.3nC, p4), diode_current, case_amps, or gate ESD diode.
DMM0022A (p24-p25): pads 23-26 are corner NC anchor tabs (0.38..0.48 x (0.175)mm pkg; (0.43) x (0.375)mm land, not wide cooling tabs). Pads 3-20 are SMD comb strips ((0.3) spine, (0.7) opening); 1, 2, 21-26 are NSMD.
On p25, `(4.7)` witness lines jog to pad 1-11/12-22 centerlines (`x=±2.35`); `lands.csv` added (all 27 pads, optional vias omitted, pads 3-20 at individual openings), so `case.csv` `land_*` are `-`.
