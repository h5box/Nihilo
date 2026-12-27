Both listed numbers are AEC-Q100 Grade 1 (Q) in the DGN (8-pin HVSSOP) package; Grade 0 (E, PWP) ratings on pp. 6-7 do not apply.
Addendum (p. 21, 22-Dec-2026) prints Op temp -40 to 150 C (matching TJ), while section 5.3 (p. 4) gives Grade 1 TA -40 to 125 C; source.csv uses p. 21 and limits.csv ambient uses p. 4.
Orderable .A plating variants and non-DGN packages (PWP, DRV, KVU) on p. 21 are omitted per forms.md.
In section 5.1 (p. 4), VIN max 45 V and VEN max VIN carry footnote (3): withstand 45 V for 200 ms.
DGN Grade 1 output tolerance (p. 5) differs by variant: -2/+2% for 3.3 V (and 2.5 V) vs -1.5/+1.5% for 5.0 V (p. 1 headline states 2%).
Quiescent/loaded current (p. 5) use DGN rows (1.9/5 uA at 0 mA; 2.7/6.5 uA at 0.2 mA); p. 1 mixes 2.7 uA typ with 5 uA max.
Dropout (p. 6) uses DGN rows (3.3 V 100 mA row is shared across Grade 1 packages); load regulation (p. 5) uses the DGN row (20 mV max).
Input capacitor (p. 14) is not required for stability; 10-22 uF is good practice (typical 10 uF). Output capacitor (p. 4) is 1-200 uF; 10 uF is only the section 5.5 test condition.
In case.csv (p. 33), land_below_across=2 and land_below_along=3 are the copper metal pad under solder mask (Note 9); the solder mask opening is 1.57 x 1.89 mm.
