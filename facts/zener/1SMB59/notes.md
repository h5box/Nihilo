The 3 W headline rating (PD = 3.0 W, RthetaJL = 25 C/W, p. 1) is at TL = 75 C with zero lead length; at TA = 25 C ambient on an FR-4 board with recommended footprint (Note 1) it is 550 mW (RthetaJA = 226 C/W), which is entered in limits.csv.
Operating and storage temperature on p. 1 is TJ, Tstg = -65 C to +150 C; no separate ambient operating range is tabulated, so ambient in source.csv is -.
Electrical Characteristics heading (pp. 2-3) states TL = 30 C unless otherwise noted, while Note 3 (p. 3) states nominal VZ is measured in thermal equilibrium with ambient temperature at 25 C.
Reverse leakage IR has no "max" or "maximum" label on pp. 2-3 (unlike ZZT, ZZK, VF, IZM), so it is placed in typical per forms.md 1.4 although Zener IR is conventionally a maximum limit.
Temperature coefficient (drift, Figs. 3-4 p. 4) and capacitance (Fig. 9 p. 5) are given only as curves, not in a table, so both are -.
esd-hbm is stated on p. 1 as Class 3 (> 16 kV per Human Body Model) and recorded as 16kV in limits.csv.
Page 1 title names automotive series SZ1SMB59xxT3G while Ordering Information prints SZ1SMB59xxBT3G; p. 3 prints only the 1SMB59xxBT3G numbers in full (footnote says include SZ-prefix devices where applicable) and omits 1SMB5950BT3G (jumps from 100 V to 120 V).
source.csv differs lists only zener=<nom>V; IZM scales with VZ and follows from the selected voltage.
Package drawing (p. 6, SMB CASE 403A-03 Issue J, doc 98ASB42669B) specifies inch as the controlling dimension; printed millimetres are used per forms.md, and L1 (0.51 REF) is not lead_length (L is the foot length).
