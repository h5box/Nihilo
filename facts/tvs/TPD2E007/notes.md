SLVS796I (Sep 2008, revised Mar 2016); package addendum dated 14-Oct-2025, DCK0003A drawing dated 11/2024.
Page 1 calls the 3-pin SOT package "DGK" once; everywhere else (pinout, tables, addendum, outline) it is DCK (SC70-3).
Excluded from source.csv: TPD2E007DCKR.A and .B (lead-finish suffixes) and obsolete 4-pin YFM parts TPD2E007YFMRG4, TPD2E007YFMTG4.
standoff is not named VRWM; 13V is from Recommended Operating Conditions VIO (-13 V to 13 V; Abs Max -13.5 V to 13.5 V).
watts left -: Abs Max continuous power dissipation for DCK is 218 mW at TA = 70 C, not TA = 25 C.
Contradiction on IEC 61000-4-2 contact ESD: p1 and §6.3 table (p4) say ±8000 V (used), while §7.3.1 text (p6) says ±12-kV.
pulse_power (170 W, 8/20 us) appears only in §8.2.2.2 (non-spec application section); Table 1 (p7) gives 150 W as the RS-232 design requirement.
reverse leakage test voltage (vr) is blank in §6.6 (p5); footnote (1) cites VCC = 5 V even though the device has no VCC pin.
breakdown has identical VBRF and VBRR rows (14 V min at IIO = 10 mA); capacitance_curve left - (table gives 10/15 pF at 2.5 V, 10 MHz, whereas Fig. 3 shows ~4-6 pF over 0..5 V).
