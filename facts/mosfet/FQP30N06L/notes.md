PDF p1 is an onsemi/Fairchild integration cover page; datasheet body starts at PDF p2 (printed p1), Fairchild Rev. C1, November 2013.
limits.csv amps and watts are - because ratings are TC = 25C only (ID = 32 A, PD = 79 W, derate 0.53 W/C), not TA = 25C.
pins.csv lists the 3 through-hole leads (G, D, S) from PDF p2; the vertical mounting tab is unnumbered and not a PCB pad, and its electrical tie is not stated.
case.csv uses the (3.00) shoulder seating plane for height ((18.95 MAX) ref) and leads_down (9.78..10.38); from the plastic bottom these are (15.38) and 12.88..13.28, body alone 9.00..9.40.
case.csv lead_width is the narrow through-hole tip (0.70..0.90); upper shoulder widths are 1.17..1.37 and 1.42..1.62, thickness 0.45..0.60, mounting hole 3.50..3.70 dia.
PDF p8 labels lead pitch 2.74/2.34 3X with no nominal 2.54 mm printed (only 2 spaces between 3 leads), and omits a recommended PCB footprint/hole size.
source.csv ambient is - because only TJ/TSTG (-55 to +175 C) is given in Absolute Maximum Ratings; the ordering table has no Op Temp column.
IGSSR is printed as -100 nA max on PDF p3; VSD is max only (1.5 V at IS = 32 A).
on_ohms_hot and plateau are - because they appear only in curves (Figures 8 and 6), not in tables.
