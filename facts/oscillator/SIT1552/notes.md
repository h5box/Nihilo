startup_time: p1 Table 1 splits -40..+85 C into three bands: -40..+60 C (180 typ / 300 max ms), +60..+70 C (350 max ms), +70..+85 C (380 max ms). Used 180 typ / 380 max ms for full industrial range (p4 text notes 300 ms).
case.csv lead_length/lead_width: 4-ball CSP (POD-35 Rev A, p9) has no flat leads, so both are -. Dimension table gives Ball Diameter b=0.30/0.315/0.33 mm, Stand Off A1=0.22..0.28 mm, MEMS Clearance A2=0.027..0.113 mm.
case.csv orientation: short pitch e=0.41 mm is X (body D=0.84 BSC -> body_along); row-to-row e1=1.00 mm is Y (body E=1.54 BSC -> body_across, span). Land pads are circular 0.25 mm NSMD copper (0.35 mm mask opening ignored).
stability: code E is -10..+10 ppm with initial offset ("all together") vs -5.0..+5.0 ppm without initial offset (p1).
supply_current: p1 gives core no-load Idd (0.99 uA typ at 1.8 V 25 C; 1.52 uA max at 1.5..3.63 V -40..85 C). p6 adds 206 nA output driver current for 1.2 uA total no-load LVCMOS at 1.8 V.
edge: first LVCMOS row taken (15 pF: 100 typ / 200 max ns); 5 pF (Vdd>=1.62 V) is 50 ns max (p2).
limits.csv: short-duration max Vdd 4.0 V (<=30 min) and temp 125 C (<=30 min) omitted from continuous limits (p3); max is 1 uA from VOL/VOH test current (p2); pin 2 renamed CLK_Out to avoid blank-splitting.
source.csv: document - (no separate SiTime doc number); SIT1552AI-JE-DCC-32.768E suffix E = 1 ku reel (p11). Also listed 4 full-printed example/template P/Ns (pp. 5, 11).
Datasheet typos: p11 examples write "32.769 kHz" for 32.768 kHz; p10 item 4 refers to "SiT1576"; p2 NanoDrive row says "tf, tf" for tr, tf.
