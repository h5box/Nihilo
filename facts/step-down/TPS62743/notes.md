VIN operating range is 2.15 V to 5.5 V to start; once started it operates down to 2.0 V (Table 7.3, p4).
Table 7.3 lists 300 mA for 2.15 V..5.5 V and 400 mA for 3 V..5.5 V; p1 and Table 5 assign 300 mA to TPS62743 and 400 mA to TPS627431.
Eight output voltages (1.2/1.5/1.8/2.1/2.5/2.8/3.0/3.3 V) are set by VSEL1-3 (internal divider ~50 Mohm typ, p8); TPS627431 has 1.3..3.1 V.
VIH TH is printed under MAX (1.1 V) and VIL TH under MIN (0.4 V) on p5, so they are entered as enable_rise/enable_fall per forms.md.
Startup delay (tStartup_delay, EN rising to switching) is 10 ms typ / 25 ms max (p6); softstart current limit ILIM_softstart is 80/150/200 mA (p6).
Control is TI DCS-Control (hysteretic + voltage mode, p8), which has no exact word in the form list so control is -.
Quiescent current when switching (no load) is 460 nA typ (p5); 360 nA typ / 1800 nA max is not switching.
High-impedance sources (e.g., coin cell) need CIN >= 10 uF (p13) rather than the 4.7 uF minimum required in Table 6-1.
YFP0008-C01 ball height is 0.13..0.19 mm, die thickness 0.283..0.341 mm, max height 0.531 mm (p21); RthetaJCtop = 1.0 C/W, RthetaJCbot = N/A (p5).
Package Option Addendum (14-May-2025, p24) also lists .Z suffix variants with identical specs/lead finish/marking; omitted like .A/.B.
