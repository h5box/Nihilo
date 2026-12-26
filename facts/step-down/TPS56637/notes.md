Document SLVSEG1A is dated July 2018-Revised September 2019; Package Option Addendum (p27) is dated 10-Nov-2025. Only TPS56637RPAR is listed (omitting .A/G4 plating variants).
ambient: p27 prints Op temp -40 to 150 C, while p1 and p4 specify -40 to 150 C operating junction temperature (TJ).
limits.csv: SW <10 ns transient abs max is -4 to 32.5 V (p4); BOOT-SW is -0.3 to 6.0 V abs and -0.1 to 5.5 V rec; AGND/PGND abs max is -0.3 to 0.3 V (omitted per rules); ESD CDM is +/-500 V; RthetaJC(top) is 28.8 C/W (no RthetaJC(bot) or watts).
max on PG: I_PGSINK 1.5 mA (VFB=0.5 V, VPG=0.5 V) is printed under TYP only (p5; p16 confirms it can sink 1.5 mA).
feedback_voltage: TJ=25 C is 0.594..0.606 V; TJ=-40..150 C is 0.591..0.609 V (p5, VOUT=5 V CCM). Rule 6c takes widest range for min/max.
quiescent_current: 140 uA is ULQ mode (p5 footnote 1: not representative of total system input current in regulation).
enable_current: p5 prints I_EN_INPUT=1 uA (VEN=1.1 V) and I_EN_HYS=4 uA (VEN=1.3 V); p14 states pull-up increases by Ih when enabled (total Ip+Ih). Left - per no-adding rule. Typo on p5: "EN failling".
overload/hiccup_wait: cycle-by-cycle valley OCL triggers UVP below 65%; T_UVP_WAIT=0.25 ms is deglitch before shutdown and T_UVP_HICCUP=25 ms is off-time before restart (p6, p15). PG upper window thresholds are 110% falling / 115% rising (p5).
input_capacitor: p20 asks for over 10 uF (plus 0.1 uF HF cap C3); Table 4 (p19) omits CIN, so typical 20 uF comes from Fig 17 (5 V, C1+C2=2x10 uF). Table 4 COUT is effective capacitance under DC bias and temperature.
case.csv/lands.csv: RPA0010A (VQFN-HR-10) has unequal HotRod bar pads (6, 8, 9), so lands.csv is provided (top view, p29, origin at PKG CL, pad 8 as main bar + 3 fingers) and land_* in case.csv are -. lead_length (7X) and lead_width (8X) cover small pads; bars 8/9 are 0.35..0.45 x 1.8..2 mm, bar 6 is 0.2..0.3 x 1.4..1.6 mm, pad 8 fingers are 0.2..0.3 mm wide.
