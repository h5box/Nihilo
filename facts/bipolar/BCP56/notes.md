BCP56T1/D (August, 2024 Rev. 16) omits SOT-223 package drawings; case dimensions and recommended footprint are taken from onsemi mechanical outline CASE 318E-04 (doc 98ASB42680B, Issue R, 02 OCT 2018) as document B.
Pad 4 (collector cooling tab) is entered as 4 (name C, kind passive) in pins.csv per §3 because it is a numbered side gull-wing tab (not a pad below the case); tab_length uses the shared gull-wing foot dimension L (0.20 mm min, L1 = 1.50-2.00 mm protrusion) because no separate tab foot length is dimensioned.
MAXIMUM RATINGS header says TC = 25C unless otherwise noted, while PD = 1.5 W specifies TA = 25C (derate 12 mW/C) on a 1.575 x 1.575 x 0.0625 in FR-4 board with 0.93 sq in collector pad (Note 2); RthetaJA = 83.3 C/W is in the Max column, and TL max is 260 C (10 s).
collector_base records VCBO = 100 V from MAXIMUM RATINGS (p.1); ELECTRICAL CHARACTERISTICS (p.2) also lists V(BR)CBO min 100 Vdc at IC = 100 uAdc, IE = 0.
gain rows are for unranked BCP56 (BCP56T1G, marking BH) under Note 3 pulse test (<=300 us, duty <=2.0%); -10 (hFE 63-160) and -16 (hFE 100-250) rank options are in source.csv.
source.csv strips footnote * from automotive AEC-Q101 S/NSV-prefixed orderable numbers; BCP56-10T3G is marked DISCONTINUED (Note 4) on p.5.
VBE(sat) (Fig. 5), Cibo, and Cobo (Fig. 3) appear only as typical curves, not in tables, so base_saturation, input_capacitance, and output_capacitance are -.
No ambient operating temperature range, RthetaJC, or RthetaJL is given, and land_outer/land_inner are not printed on 318E-04.
