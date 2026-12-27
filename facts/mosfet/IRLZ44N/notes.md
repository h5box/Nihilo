Source is International Rectifier (acquired by Infineon) datasheet PD - 94831 dated 11/11/03 from RS Online (docs.rs-online.com); infineon.com robots.txt returned an AWS WAF challenge and PD - 94831 has no ordering table (IRLZ44NPBF kept from list; PDF prints IRLZ44NPbF).
A newer Infineon Rev. 2.1 (2026-08-12) appears in search results on infineon.com but was not fetched.
volts: VDSS = 55V is not a row in Absolute Maximum Ratings (p.1); taken from V(BR)DSS min 55V on p.2 (also shown in p.1 headline box).
amps and watts are - because ratings are at TC = 25C (ID = 47A, PD = 110W, derating 0.71 W/C; ID @ TC = 100C = 33A), not ambient TA = 25C.
Qg (48 nC), Qgs (8.6 nC), and Qgd (25 nC) on p.2 are all in the MAX column (no TYP printed) at VGS = 5.0V.
RthetaCS (case-to-sink, flat, greased surface) is typ 0.50 C/W on p.1; no theta_jl printed.
gate_ohms is not printed (RG = 3.4 ohm on p.2 is the external switching test resistor; RG = 25 ohm is for avalanche test).
TO-220AB (p.8): controlling dimension is inch; mm values copied directly. Tab is marked lead 4 (Drain), recorded as EP. Overall height 14.84..15.24 mm includes tab (tab height above plastic 6.10..6.47 mm, tab thickness 1.22..1.32 mm, hole dia 3.54..3.78 mm).
TO-220AB lead upper shoulder is 1.15..1.40 mm wide (3.55..4.06 mm long), tip thickness 0.46..0.55 mm; lead_width records tip width 0.69..0.93 mm. No land pattern printed.
