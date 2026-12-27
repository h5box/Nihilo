No document number is printed; footer reads "Revised: 05/26/2023" (no rev letter/number, so revision is `-`, date `05/26/2023`). Source is a Littelfuse PDF mirrored on static.chipdip.ru (marked "Downloaded from Arrow.com.").
Ordering Information (p.1) uses `0297xxx.WXNV` (Package Size 3000, container type unstated so packing=`-`) and Ratings (p.2) uses `0297010._` / `0297020._`; no full order numbers are printed, so only the two listed numbers are in source.csv.
0297010.WXNV and 0297020.WXNV are Ag-plated MINI fuses (UL 248, SAE J2077, ISO 8820-3); Sn-plated `0297xxx.WXT` is not UL recognized.
Recommended Environmental Temperature is -40C to 125C (p.1); footnote notes ~130C limit for Sn plating and up to 150C at the terminal interface for Ag plating.
Strong ambient derating (p.3, 20% temp security margin): 10A derates to 9.2A at 20C and 6.5A at 100C; 20A derates to 17A at 20C and 12A at 100C. The Temperature Table stops at 100C while the curve extends past 125C.
No speed class (fast/slow) or AC voltage rating appears in this PDF, so speed and volts_ac are `-`. Typical I2t is an average pre-arcing value from breaking capacity tests (p.2).
Time-Current Characteristics (p.3) give 110% opening time as 360,000 s (100 h) min / infinity max; infinity is written `-`. Typ. voltage drop test cables are 1 mm2 (10A) and 2.5 mm2 (20A).
Dimensions (p.2) are mm reference-only with no tolerances; PDF refers to a separate outline drawing (not found on allowed mirrors). Mapped body_across=10.9, body_along=3.8, height=8.8, leads_down=7.5, lead_width=2.8, span=- (single-row vertical blades); blade thickness is 0.8 mm and pitch is not printed.
No recommended footprint/land pattern (plug-in blade fuse).
