source.csv omits `.A` plating variants (p.34); Op temp (p.34) is -40..150 C while p.1 Features states AEC-Q100 Grade 1 -40..+125 C ambient (S5.3/5.5 use TJ=-40..150 C).
limits.csv amps uses S5.3 I_LOAD MAX 1.25 A (NOM 1 A; p.1 headline 1 A). SW to GND 20 ns transient is -3 V (p.4).
BST to SW abs max is -0.3..5.5 V (p.4); over-supply records +5.5 V above SW (counts_from=SW).
R_DSON-LS is 0.33 ohm in S5.5 (p.5) vs 0.34 ohm in p.1 Features; used S5.5.
F_SW depends on V_OUT and R_RON (Eq. 1/12/15); 300 kHz at rt=100kohm is for V_OUT=12 V (S7.2.2.2, p.17).
off_time_least is 50 ns typ (p.13), forced to 250 ns if t_ON < 300 ns; overload uses peak 1.5 A + foldback valley 1.2 A (frequency foldback, p.12-13).
I_Q-SLEEP1 (10.5/25 uA, enabled non-switching) used for quiescent_current; I_Q-ACTIVE is 600/880 uA (p.5). V_BST-UV is 2.7/3.4 V (p.5); no fixed V_IN UVLO.
S5.5 misprints V_PG-UTH (V_FB rising) as "high to low"; p.14 states PGOOD releases >95% and pulls low <90% of V_REF.
input_capacitor (2x2.2 uF=4.4 uF) and output_capacitor (2x22 uF=44 uF) from Table 7-1 (p.17, V_OUT=12 V); Fig. 7-1 prints 2.2 uF/47 uF, p.19 says >=2.2 uF C_IN.
case.csv uses DDA0008B (4214849/B 09/2025, p.28-29; copper EP land 2.95x4.9 mm, mask opening 2.71x3.4 mm); legacy p.31-33 (2011-2012) differs (EP 1.65-2.40x2.65-3.10, land centres 5.75, 2.2x0.5).
