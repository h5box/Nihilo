Two DDA package drawings appear: DDA (R-PDSO-G8) (2011-2012, pp. 34-36, used here as first printed) and DDA0008B (09/2025, pp. 37-39), which differs in thermal pad (2.11-2.71 x 2.8-3.4 mm) and land pattern (centres 5.4, length 1.55, width 0.6, mask opening 2.71 x 3.4 mm; copper still 2.95 x 4.9 mm).
On p. 36, land_below_across/along are the copper rectangle (2.95 x 4.90 mm, "solder mask over copper"); the solder mask opening is 2.40 x 3.10 mm.
Thermal pad EP (PAD, p. 4) requires a direct thermal connection to a ground plane so kind is ground, though Table 5-1 notes it is not meant as an electrical interconnect.
Absolute Maximum Ratings (p. 5) also list SW to PGND <10 ns transients (-3.5 V to 70 V) and CBOOT to SW low (-0.3 V; over-supply holds only high 5.5 V).
Recommended Operating Conditions (p. 5) footnote (2) says EN and PG must not exceed VIN + 0.3 V; operating uses the printed 65 V and 18 V limits. Page 1 says VOUT up to 95% of VIN; Table 6.3 prints 1 V to 28 V.
VCC UVLO (p. 6 table: 3.6/3.8/4.0 V rising, 3.1/3.3/3.5 V falling) monitors the internal VCC LDO (in dropout near VIN); text on p. 13 says about 3.7 V and 3 V.
enable_rise uses VEN-VOUT-H (starts switching); VEN-VOUT-HYS is 110 mV typ (enable_fall not computed), and standby/LDO thresholds are VEN-VCC-H max 1.14 V and VEN-VCC-L min 0.3 V.
overload is hiccup for short circuits (VFB < 0.4 V, tHC ~94 ms, ~20 ms current-limit burst per cycle; disabled in dropout), with cycle-by-cycle current limit for normal overloads.
good_rise (95%) is from Figure 7-1/7-2 (p. 11) as VPG-LOW-UP; Table 6.5 (p. 7) lists only upper window VPG-HIGH-UP (105/107/110%), VPG-LOW-DN (90/93/95%), and hysteresis (1.5% typ).
input_capacitor least (2.2 uF) is from p. 19 text; Table 8-1 (p. 17) lists 1 x 2.2 uF + 220 nF HF bypass (2.42 uF). Max total COUT is 10x design value or 1000 uF (p. 19); for 12 V, Table 8-1 lists 3 x 10 uF vs Table 8-4 (p. 25) 3 x 22 uF (both agree on 3 x 22 uF for 3.3 V).
