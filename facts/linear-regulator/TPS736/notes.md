Dual silicon: non-M3 orderables (incl. TPS73633DBVR, TPS73601DBVR) ship as either new silicon (CSO: RFB) or legacy silicon (CSO: DLN); M3 guarantees new silicon only (p28 Table 8-1).
Rule 6d picks first-printed new silicon for theta-ja (185.2 vs legacy 221.9 C/W, p4-5) and theta_jb (53.1 vs 51.9 C/W), and first-printed legacy silicon for current_limit (400-800 vs new 500-800 mA, p6) and quiescent_current (max 550 vs new 630 uA, p6).
shutdown_current uses the full-range new-silicon row (-40 to 125 C); legacy row (-40 to 100 C) prints the same 0.02 uA typ / 1 uA max (p6).
TPS73633DBVR (pin 4 = NR) and TPS73601DBVR (pin 4 = FB) differ in pinout; pins.csv and values.csv carry a part column.
output_tolerance is -1 to 1 % over VIN/IOUT/T with TYP +/-0.5% (typical left as -); for TPS73601 external resistor tolerance is excluded and tests run at VOUT=2.5V (p6).
adjust_range gives formulas VFB to 5.5 - VDO in table 5.6 (p6), so 1.20V to 5.5V is taken from p1.
output_capacitor is 0 uF min (capacitor-free; COUT x total ESR >= 50 nohm x F advised against ringing with parallel low-ESR caps, p21); 0.1 uF used in p6 tests, 1 uF nominal on p22, 10 uF in p20-21 examples; input_capacitor optional (0.1-1 uF good practice, p20-21).
reverse is blocked, but EN must be pulled low before VIN is removed (stored gate charge); internal 80 kohm divider still loads OUT; on TPS73601 reverse current can flow when VFB > VIN + 1.0V (p18), and IREV covers fixed versions only (p6).
Legacy silicon caveat: for VOUT(nom) < 1.6V, when VIN <= 1.6V the output locks to VIN unless disabled before powering down VIN (p6 note 2).
TPS73601DBVR1G4 and TPS73633DBVR1G4 are kept in source.csv (no DBVR1 base rows exist; only .A and duplicate G4 plating suffixes omitted); obsolete DBVT rows lack reel qty (-).
