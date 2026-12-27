Official STMicroelectronics DS0422 Rev 36 (September 2018, 55 pp.) from docs.rs-online.com; st.com is on the skip list.
Table 27 distinguishes TO-220 single gauge (L7805CV, L7812CV) from dual gauge (-DG, excluded: F=1.23-1.32 mm vs 0.51-0.60 mm); TO-220FP and D2PAK excluded.
Packing: L7805CDT-TR is reel 2500 (Table 26, p. 49); TO-220 tube drawing (Fig. 42, p. 39) gives no unit count, so packing is -.
Pin numbers are not printed in Fig. 3 (p. 3); TO-220 has 4 pads (1=IN, 2=GND, 3=OUT, EP=GND), DPAK has 3 pads on Fig. 44 footprint (1=IN, 2=OUT, EP=GND; trimmed center lead tied to tab).
limits.csv: watts is - (Internally limited, Table 1); junction is TOP (0..125 C, also in junction_most); ambient and esd-hbm are not printed. operating IN uses full-temp VO range (7..18V, 14.5..25V); 25 C line-reg ranges are 7..25V and 14.5..30V.
Table 1 sets VI max = 40 V for L7824 (VO=20, 24 V) vs 35 V for 5-18 V; A versions have 2% tolerance (p. 1) and AB extends TJ to -40..125 C.
current_limit is Iscp (2.2 A) and short_current is foldback Isc (0.75 A / 0.35 A at VI=35 V); quiescent_current Id max 8 mA at IO=500 mA header (delta-Id max 0.5 mA load, 0.8-1 mA line).
reverse is diode: Fig. 28 note (p. 29) warns VO > 6 V with high-cap loads needs an external diode (note misprints "Figure 23" for Fig. 28). CI >= 0.33 uF (p. 22); CO = 0.1 uF optional for stability.
RthJC (Table 2, p. 4) has no side specified and is entered in theta_jc_bottom (5 C/W TO-220, 8 C/W DPAK) because both cases have an exposed metal tab.
DPAK Fig. 44 (p. 41): land_pitch is 4.572 mm (between the two outer lead pads), land_inner 1.8 mm min, and the 6.3 x 6.1 mm tab/thermal pad is in land_tab_width/land_tab_length.
