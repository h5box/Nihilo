document: Footer prints "Doc ID 10203 Rev 5" (October 2009); entered document="Doc ID 10203", revision="5", date="October 2009" per forms.md §2.
Only STTH1R06A (SMA) is listed in source.csv; Table 9 (p8) also lists DO-41 (STTH1R06, STTH1R06RL) and SMB (STTH1R06U) variants in other packages.
limits.csv: Table 2 IFSM is 20 A for SMA/SMB (25 A is DO-41). Table 3 gives Rth(j-a) only for DO-41 (70 C/W), not SMA; Fig 15 (p5) plots SMA Rth(j-a) vs copper area (~80 C/W at 1 cm2), not used for theta-ja.
values.csv forward: Table 4 (p2) gives VF max 1.7 V at Tj=25 C (IF=1 A) and typ 1.0 V / max 1.25 V at Tj=150 C; p1 Table 1 headline VF (typ) 1.0 V is the 150 C value.
values.csv forward_curve: Fig 2 (p3) has no typical curve at Tj=25 C (only 25 C max, 125 C typ, 125 C max), so left as -.
values.csv recovery: Table 5 (p3) lists two trr rows at Tj=25 C; took the first (max 25 ns at IF=0.5 A, Irr=0.25 A, IR=1 A). Second row: typ 30 ns / max 45 ns at IF=1 A, dIF/dt=-50 A/us, VR=30 V.
values.csv capacitance: no table value; Fig 13 (p5) curve shows ~20 pF at 1 V, ~9 pF at 10 V, ~4 pF at 100 V (Tj=25 C, 1 MHz), left as - per rules.
Table 10 (p8) Revision 5 (30-Sep-2009) updated Table 8 (DO-41) package dimensions; footer date is October 2009.
