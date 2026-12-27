SMD-4 Option 7 only (SFH617A-3X007T, -1X007T, -2X017T, -3X017T); DIP-4, Option 6, and Option 9 (standoff 0.1±0.1 mm, land inner gap 7.7 mm) excluded.
SFH617A-3X017T note (1) says also available in tubes without T, but SFH617A-3X017 is not printed in full; p8 shows 13" reel/tape for Options 7/9 without reel qty (packing=-; DIP-4 tube is 100/tube).
-2X017T and -3X017T add DIN EN 60747-5-5 (VDE 0884-5) option 1 certification; differs tracks CTR bin only (-3X017T is - as CTR matches -3X007T).
Schematic p1 labels pin 2 (LED cathode) as C; mapped to K per forms.md to distinguish it from collector pin 4 (C).
No total package Pdiss is printed: p2 lists LED Pdiss 70 mW and "Ouput" [sic] Pdiss 150 mW separately (p4 PSO 700 mW is safety rating); IFSM=2.5 A (tp<=10 us), ICM=100 mA (tp/T=0.5, tp<=10 ms), VECO=7 V.
No Tj limit is printed (Tamb=-55..110 C, Tstg=-55..150 C, TS=175 C safety limit; p4 climatic class 55/115/21); p9 gives ESD level HBM class 2 with no voltage.
VF on p2 is specified at IF=60 mA (abs max continuous current); light_curve read from p5 Fig. 4 at 25 C (1/5/20 mA: 1.08/1.15/1.23 V).
rise_time/fall_time use non-saturated values (RL=75 ohm); saturated SFH617A-3 times (IF=10 mA, RL=1 kohm per p4 Fig. 2) are much slower (tr=3 us, tf=14 us, ton=4.2 us, toff=23 us); fall_time_weak is - because Fig. 14 (p6) plots ton/toff only (toff~94 us at RL=10 kohm), and Fig. 10 (VCE=10 V) Tamb=25 C curve is cross-matched to Fig. 8 (VCE=5 V) since leader arrows sit slightly left.
p1 headline 5300 VRMS is the t=1 s test voltage per p4; 1-min VISO is 4470 VRMS (both VISO and VIORM=890 Vpeak say "Maximum", placed in most).
p4 safety table states creepage/clearance >=7 mm for SMD-4 option 7/9, whereas p1/p7 Option 7 drawings show >8 mm / 8 min.; p7 gives body thickness 3.5±0.3 mm and standoff 0.35 +0.25/-0.3 mm separately (height=-), and upper lead shoulder 0.85±0.1 mm vs foot width 0.5±0.1 mm (lead_width).
