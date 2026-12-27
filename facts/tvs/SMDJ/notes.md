littelfuse.com is on the blocked list, so this Rev JC.10/29/20 PDF was fetched from authorized distributor marubun.co.jp (same revision as Mouser search snippet).
watts is - because p.1 gives PD = 6.5 W only "on Infinite Heat Sink at TL=50C" (not 25C ambient); ambient in source.csv is - because only TJ (-65 to 150C) is printed.
RthetaJA = 75 C/W (typical, 8.0 x 8.0 mm copper pads per terminal, Note 2, p.1); RthetaJL = 15 C/W typ.
SMDJ24A, SMDJ48A, and SMDJ58A are single-die unidirectional parts (PPPM = 3000 W 10/1000us; VF < 3.5 V at 100 A; IFSM = 300 A at 8.3 ms).
p.2 table lists 108 full part numbers (54 uni, 54 bi); trailing * marks stacked-die 4000 W parts (SMDJ150CA-170CA and SMDJ180A-440CA) and is omitted from source.csv names. -T7 (500/reel) is shown only as a key on p.6.
capacitance_curve was read from Fig. 5 (p.4) on the "Uni-directional V=VR" dashed curve at midpoint VBR (log-log x-axis is VBR, not VR).
p.1 Features says "Typical IR less than 2uA when VBR min>12V", while p.2 table lists Maximum IR = 2 uA at VR; table value recorded in most.
DO-214AB dimension A (2.900-3.200 mm) is lead_width, B is body_across, C is body_along, G is span, and land dimensions I/J/K/L are min/max limits (land_centres and land_outer not printed).
