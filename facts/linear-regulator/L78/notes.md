Datasheet DS0422 (Rev. 36, September 2018; 55 PDF pages) downloaded from docs.rs-online.com (`st.com` skipped per README).
source.csv: listed all 23 TO-220 single-gauge and 1 DPAK (`L7805CDT-TR`, reel 2500 from Table 26 p.49) order codes; omitted TO-220 dual-gauge (`-DG`) as separate outline (sec. 8.1); no ambient temp or TO-220 tube qty printed.
pins.csv: TO-220 has 4 pads (pins 1-3 plus GND tab `EP`); DPAK has 3 PCB pads (1, 3, `EP`; middle stub lead merged with tab, Fig. 43/44).
limits.csv: `amps=1.5A` from p.1 (Table 1 says internally limited); `watts` internally limited; `operating` on `INPUT` uses full-temp `VO` range (`7..18V` L7805C, `14.5..25V` L7812C; line reg is `7..25V`/`14.5..30V` at 25C).
limits.csv: `junction=0C..125C` (C grade); no ambient temp or ESD ratings given.
values.csv: `output_tolerance` not printed in % for C grade (only 2% for A version on p.1); `current_limit=2.2A` (`Iscp`) and `short_current=0.75A`/`0.35A` (`Isc` foldback at VI=35V).
values.csv: `input_capacitor` p.22 calls for 0.33 uF or larger if far from filter; `output_capacitor` 0.1 uF improves transient response (not required for stability); `reverse=diode` from Fig. 28 note p.29 (VO>6V high-cap load discharges via BE junction on input short).
values.csv: thermal shutdown noted (p.1, p.22) with no temperature value; `theta_jc_bottom` uses `RthJC` (tabbed cases: 5 C/W TO-220, 8 C/W DPAK).
case.csv: TO-220 single-gauge (Table 20 p.36; H1=6.20..6.60, F=0.51..0.60, dia P=3.75..3.85, no footprint); DPAK Fig. 44 p.41 single 6.3x6.1 mm pad entered as `land_below_along`/`land_below_across`.
