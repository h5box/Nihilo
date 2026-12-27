Genuine onsemi datasheet MMSZ5221BT1/D Rev. 17 (March, 2024), served by RS Online; page 7 embeds CASE 425 Issue H (98ASB42927B, 29 Feb 2024).
watts is `-`: p.1 Maximum Ratings specifies PD=500 mW on FR-5 (3.5 x 1.5 in, min footprint) at TL=75C (not TA=25C), derated 6.7 mW/C; Fig.3 (p.5) shows PD vs TA ~0.37 W at 25C (consistent with RthetaJA=340 C/W). RthetaJL=150 C/W.
esd-hbm: p.1 features state "Class 3 (> 16 kV) per the Human Body Model"; recorded 16kV in `high`.
VF discrepancy: p.2 header prints VF=0.95 V Max. @ IF=10 mA, while p.3 (5% table) and p.4 (2% table) both print VF=0.9 V Max. @ IF=10 mA; used p.3 value (0.9V) for BT1G parts.
VZ is specified at thermal equilibrium TL=30C+/-1C (Note 4, p.3). ZZT/ZZK use IZ(AC)=0.1*IZ(DC) at f=1 kHz (Note 5).
p.2 defines IR as "Reverse Leakage Current @ VR" (unlike ZZT/ZZK, no "Maximum") and p.3 header omits "Max", so IR is in `typical` per rule 4 (Fig.8, p.6 shows typical IR far lower, ~0.001 uA at 25C).
source.csv splits the four "/T3G" rows (5242B, 5254B, 5258B, 5272B) into separate BT1G (reel 3000) and BT3G (reel 10000) lines; SZ-prefix automotive parts are omitted as key-derived (footnote only). 5271B is absent from p.3.
case.csv: in Detail A (p.7), the table lists L=0.25 REF. while the left extension line for (L) visually reaches the body corner; copied 0.25 as printed. The angle symbol theta prints as a missing glyph on p.7.
