NRVBS2040LNT3G (p1 ordering table *) is the AEC-Q101/PPAP qualified automotive variant in the same SMB package; Rev 8 (10/6/2025, p5) removed EOL NRVBS2040LT3G.
esd-hbm is 16000V from p1 "Human Body Model = 3B (> 16000 V)"; Machine Model is "C (> 400 V)".
surge_time 8.3ms corresponds to "Halfwave, Single Phase, 60 Hz" on p2 (not printed directly in ms).
amps_temperature is 103C (where=case, TC = 103 C, p2); Fig 5 (p3) plots IO vs lead temperature TL.
forward holds TJ = 25 C MAX values (p2); at TJ = 125 C, MAX VF is 0.34 V (IF = 2.0 A) and 0.45 V (IF = 4.0 A).
forward_curve reads Fig 1 (p3, TJ = 25 C) at 0.2 A (1/10 of 2 A) and 2 A; 0.02 A (1/100) is below the plot's 0.1 A floor and is omitted.
reverse_curve reads Fig 3 (p3) at VR = 8 V (1/5 of 40 V) for TJ = 25 C and 100 C.
capacitance is - (no table entry; forms.md rule 3); Fig 7 (p4, TJ = 25 C) plots ~500 pF near 0.3 V, ~200 pF at 5 V, ~150 pF at 10 V, ~110 pF at 20 V, ~85 pF at 40 V.
theta-ja (78 C/W, p2) uses 1 x 0.5 in/lead pads on FR4; theta_jl (22.5 C/W, p2) uses min pads (0.108 x 0.085 in, matching p6 footprint).
Page 6 SMB (CASE 403A-03 Issue J, 98ASB42669B) has CONTROLLING DIMENSION: INCH; millimeter table values are recorded (Fig 8 p4 also mislabels 22.5 C/W as Rtja).
