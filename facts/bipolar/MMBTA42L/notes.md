Rev 15 (9/8/2026) adds four -NC OPNs to the order table on p4; S-prefix variants are AEC-Q101 automotive (marked * on p4).
MMBTA43LT1G also shares this sheet (differs: VCEO 200V, VCBO 200V, Ccb 4.0pF max; ICBO/IEBO test voltages 160V/4.0V vs 200V/6.0V).
No operating ambient range or peak collector current is printed (p1 lists TJ, Tstg -55 to +150 C; Fig 8 p4 shows 10 ms and 1.0 s SOA curves only).
watts (225mW) and theta-ja (556C/W) use the standard FR-5 row (1.0x0.75x0.062 in, consistent with 1.8 mW/C derating); alumina substrate (300mW, 417C/W) is smaller in area (0.4x0.3 in) but ceramic.
ON characteristics (gain, saturation, base_saturation) are pulse-tested (Note 3, p2: pulse width <= 300 us, duty cycle <= 2.0%).
output_capacitance is printed as Ccb (collector-base capacitance, VCB=20V, IE=0, f=1.0MHz, 3.0pF max); no tabular VBE(on) or Cib (curves only in Figs 4 and 6).
Case 318 Issue AV (01 Dec 2026, 98ASB42226B, p6-7) is embedded; Style 6 is 1=B, 2=E, 3=C. Package table prints e=1.78/1.90/2.04 mm (pin 1 to 2); pitch=0.95 mm follows forms.md and footprint label "0.95 PITCH".
lead_length uses L (foot to 0.25 gauge plane, 0.30/0.43/0.55 mm) rather than L1 (tip to body wall, 0.35/0.54/0.69 mm). No theta_jc or theta_jl.
