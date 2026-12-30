Exact edition: Omron G5NB, Cat. No. J143-E1-17, rev 17, date 0521(0207) (6 pp.). farnell.com timed out on robots.txt; downloaded identical edition from docs.rs-online.com (omron.com skipped per README).
Only the 3 listed numbers (G5NB-1A-E_DC5/DC12/DC24, High-capacity -E, flux protection, tray 100 pcs) are in source.csv; Ordering Information (p1) uses wildcard voltages. Note 1 prints G5NB-1A DC5 as an example only (Standard, not -E).
Contacts (p2, High-capacity): Rated load 5 A at 250 VAC (switch_ac) and 3 A at 30 VDC (switch_dc, amps); Max switching voltage 250 VAC / 30 VDC (volts=30V); Carry/max switching current 5 A. p3 curve confirms 3 A DC / 5 A AC.
Approved Standards (p5) list UL/CSA 5A 30VDC (6k ops) and VDE 5A 30VDC (10k ops); per p5 disclaimer and forms.md, p2 Ratings table governs.
load_least = 10 mA at v=5Vdc from p2 Characteristics "Failure rate (P level) (reference value) *3: DC5V 10mA" (120 ops/min; Omron's min applicable load row).
cycles_loaded = 100000 (first High-capacity line on p2: 250 VAC, 5A; 200000 ops at 30 VDC, 3A; 1800 ops/h). cycles_free = 5000000 min.
coil_ohms (p2 Note 1): +/-10% at 23C (not computed into least/most). coil_most = 170% at 23C (High-capacity; p2/p3 note: varying voltage max, not continuous). -PW values (10-31%, 32 mW) do not apply.
p4 dimensions: body 20.4 avg / 20.5 max x 7.0 avg / 7.2 max, height 15.0 avg / 15.3 max, leads_down 3.4 mm. Mixed pin sizes (lead_width=-): coil 1/4 0.4 mm sq, COM 2 0.27x0.8 mm, NO 3 0.33x0.8 mm.
lands.csv mirrored left-right from p4 Bottom View (top/part view, origin pad 1, tolerance +/-0.1 mm, four 1.1 mm drills, no copper pad sizes). case_x = 1.05 - 20.4/2 = -9.15 mm (-9.20 if using 20.5 max), case_y = 1.15 - 7.0/2 = -2.35 mm.
