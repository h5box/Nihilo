Edition SNVSBD7B (Oct 2019 - Rev Nov 2025) includes two conflicting DDA package drawing sets: older DDA (R-PDSO-G8, 2011-2012, p34-36) and newer DDA0008B (4214849/B 09/2025, p37-39).
Used newer DDA0008B (p37-38): below 2.11..2.71 x 2.8..3.4 mm, land_centres 5.4 mm, land 1.55 x 0.6 mm, copper pad 2.95 x 4.9 mm (mask opening 2.71 x 3.4 mm). Older p34-36 had below 1.65..2.40 x 2.65..3.10 mm, centres 5.75 mm, land 2.2 x 0.5 mm (stencil 2.15 x 0.45 mm), copper 2.40 x 3.10 mm.
input_capacitor: Table 8-1 (p17) lists CIN as 1x2.2 uF + 220 nF (2.42 uF total); §8.2.1.2.5 (p19) requires min 2.2 uF ceramic bulk cap plus a separate 220 nF HF bypass cap.
output_capacitor: Table 8-1 (p17) 3.3 V row lists min 2x22 uF (44 uF) and nominal 3x22 uF (66 uF); §8.2.1.2.4 (p19) limits total COUT to ~10x design value or 1000 uF, whichever is smaller.
limits.csv: SW to PGND <10 ns transients are -3.5 V to 70 V (p5). Footnote (2) in Recommended Operating Conditions (p5) states EN and PG must not exceed VIN + 0.3 V; BOOT abs max is CBOOT to SW (-0.3 V to 5.5 V, p5), mapped to over-supply with counts_from=SW.
PG max sink current 4 mA comes from §7.3.1 text (p10), not a ratings table.
enable: VEN-VOUT-H has typ between min/max so recorded as enable_rise; Table 6.5 (p6) also lists VEN-VCC-H (1.14 V max), VEN-VCC-L (0.3 V min), and VEN-VOUT-HYS (110 mV typ).
good_rise 95% comes from Figs 7-1/7-2 (p11, VPG-LOW-UP); Table 6.5 (p7) gives VPG-LOW-DN 90/93/95% and VPG-HYS 1.5% typ (upper window VPG-HIGH-UP 105/107/110% omitted per rules).
lockout: Table 6.5 (p6) lists VCC UVLO 3.6/3.8/4.0 V rising and 3.1/3.3/3.5 V falling; §7.3.4 text (p13) loosely says ~3.7 V / ~3 V.
Packaging Addendum (p32) lists LMR36510ADDAR.A and LMR36510FADDAR.A (plating variants, omitted); LMR36510FADDAR differs in light_load=fixed (FPWM).
