WSON-10 (DPR) variants (LM5104SD/NOPB, LM5104SDX/NOPB) and TI .A/.B suffixes omitted from source.csv; LM5104M/NOPB is Obsolete with no packing qty (p. 17).
Package Option Addendum (p. 17) is dated 10-Nov-2025; Pack Materials pages (p. 19-20) are dated 10-Nov-2026; datasheet revision is D (December 2014).
limits.csv ambient (-40C..125C) is from Op temp on p. 17; §6.3 gives recommended operating junction temperature -40C..125C.
over-supply on HB (18V above HS) also has VHB to VHS min = -0.3V; HO also has min = VHS - 0.3V (p. 4).
HS recommended slew rate is < 50 V/ns (§6.3, p. 4).
dead_time lists TD1 (rdt=10kohm: 58/90/130 ns); §6.5 also prints TD2 (rdt=100kohm: 140/200/270 ns). Recommended RT range is 5k-100k; §7.3.1 states 1 mA current limit while §6.5 prints IRT 0.75/1.5/2.25 mA.
§6.5 supply current conditions say LI = HI = 0 V even though LM5104 has only one input IN.
rise_time/fall_time list the first printed line (cl=1000pF: 15 ns typ); §6.6 also prints CL=0.1uF (3V to 9V): 0.6 us typ.
Turn-on propagation delay is not in table §6.6 (only turn-off tLPHL/tHPHL = 25/56 ns); turn-on delay vs RT appears only as curves (Figs. 13, 14, 17).
input_rise/input_fall hold VIH (1.8 typ / 2.2 max V) and VIL (0.8 min / 1.8 typ V) because §6.5 prints them as thresholds with typical values rather than VIH min / VIL max levels.
