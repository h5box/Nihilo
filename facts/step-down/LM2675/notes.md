absolute VSW: p5 prints -1 V in the MAX column (MIN blank) for "Switch voltage to ground"; copied verbatim per forms.md 1.4/1.11 (physically the negative switch excursion limit).
inductor/output_capacitor/input_capacitor: no VOUT-keyed inductor table exists (Table 7-2 lists L4-L30; Table 7-3 is output caps by VOUT x L). Used first body schematics per rule 1.3: Fig. 7-1 (p15, VOUT=5 V) and Fig. 7-6 (p22, VOUT=20 V), both L1=68 uH, COUT=47 uF, CIN=22 uF.
Other app values: p1 typical app (5 V, 8-40 V) shows 47 uH / 68 uF / 100 uF; worked 5 V/12 V/1 A example (pp. 16-18, Fig. 7-8) picks 33 uH / 68 uF (Table 7-3 typo "10010" for 100/10); worked 20 V adj example (pp. 23-24, Fig. 7-9) picks 68 uH / 33 uF.
boot_capacitor: Table 4-1 (p4) says 470 nF, contradicting p1, Figs. 7-1/7-6/7-8/7-9, and 7.2.1.2.6/7.2.2.2.6 (pp. 20, 26) which mandate 0.01 uF (10 nF) 50 V ceramic; 0.01 uF taken.
duty_most: p7 Table 5.8 labels D as "Minimum duty cycle" with 95% (25 C) and 0% (-40..125 C), an apparent misprint for max 95% / min 0%; 95% taken.
shutdown_current: p7 Table 5.8 gives 50 uA typ (150 uA max over temp); p13 text says 20 uA (and twice writes "LM2674", legacy typo).
enable_current: p7 Table 5.8 tests I_S/D at ON/nOFF=0 V (off); Fig. 5-9 (p9) shows ~18-20 uA sourcing across 0-4 V. control: text does not name mode; Fig. 6.2 (p12) shows fixed V_RAMP (0.6-3.2 V) PWM comparator (voltage-mode).
overload: p14 describes cycle-by-cycle current limit with duty-cycle drop and frequency foldback under extreme short circuit (limit taken).
source.csv: includes all 8 non-.B SOIC (D) | 8 parts from pp. 31-32 (.B plating variants, PDIP, WSON excluded). case.csv uses mm from D0008A (pp. 38-39).
