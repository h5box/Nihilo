Pin 2 is a trimmed stub with no pad on the p.6 footprint and omitted from the p.1 schematic (p.7 generic Style 3 lists pins 1/3 anode, 2/4 cathode); tab pin 4 is entered as EP (name K), so pads is 3.
SBRD8835LT4G-VF01 (p.1) is the AEC-Q101 automotive prefix with identical electrical specs and DPAK case, so differs is -. Rev 15 (p.5) removed discontinued SKUs (MBRD835LG, SBRD8835LG, SBRD8835LG-VF01, SBRD835LT4G-VF01, SBRD8835LT4G); p.1 still has leftover text "Shipped 75 Units Per Plastic Tube".
Sheet date is December, 2025 (Rev. 15, p.1; Rev History p.5 says 12/16/2025), while bundled CASE 369C Issue L outline (p.6-7) is dated 24 AUG 2026.
surge_time is 8.3 ms from p.2 "halfwave, single phase, 60 Hz" (no ms value printed).
reverse table (p.2) specifies TC (+25 C, +100 C) and "Rated dc Voltage" (35 V), pulse width 300 us, duty <=2%; amps is rated at TC = 88 C; esd-hbm is class 3B (> 8000 V) on p.1.
Contradictions/misprints: p.1/p.2 rate TJ to 150 C while Figs 6-9 (p.4) state TJ = 125 C; Fig 1 (p.3) y-axis misprints (mA) instead of (AMPS); Fig 3 (p.3) x-axis misprints VF for VR; Fig 6 (p.4) labels RthetaJA = 6 C/W on a TC heatsink plot; Fig 4 (p.3) extends two grid ticks below the 0.01 label.
capacitance is - because p.4 Fig 5 is a curve only (not marked curve in forms.md).
case.csv: body_across is D, body_along is E, lead_length is L (L1 = 2.90 REF is overall reach), lead_width is b (b2 is upper shoulder), tab_width is b3, tab_length is L3, below_across is Z (3.93 min; no separate width arrow, Note 3 bounds pad within b3/L3/Z). L4 (max 1.01 mm) is in table without a drawing leader.
Footprint (p.6): land_pitch, land_centres, and land_outer are not printed (6.17 mm is outer-to-outer width of pads 1 & 3, implied 4.57 mm pitch); 5.80 x 6.20 tab pad is under land_tab_*.
