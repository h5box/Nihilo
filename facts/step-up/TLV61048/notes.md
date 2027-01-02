Limits: ambient is -40C..85C from the EC table header (p. 5); Package Option Addendum (p. 17) lists Op temp -40 to 125C (matching TJ in Rec. Op. Conditions p. 4), and VREF PWM row (p. 5) prints TA=-40C to 125C.
Values: frequency takes the FREQ=low (1 MHz) row (850/1000/1250 kHz, p. 5) per forms.md; FREQ floating/high corresponds to the first row (430/550/630 kHz, nominal 600 kHz), though p. 5 omits the FREQ pin condition on both rows.
Values: VEN_H (1.2V) is printed under MAX and VEN_L (0.4V) under MIN (p. 5), so they are recorded as enable_rise and enable_fall thresholds per forms.md.
Values: output_capacitor combines the MIN effective capacitance (3uF, Rec. Op. Conditions p. 4) with the recommended nominal 10uF from Typical Applications (Fig. 7 p. 10, Fig. 14 p. 14) and Table 3 (p. 12).
