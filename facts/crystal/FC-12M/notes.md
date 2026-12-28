Primary source: official Seiko Epson per-part-number PDF FC-12M_X1A0000610006_en.pdf (download.epsondevice.com; www.epsondevice.com/robots.txt allows /crystal/, no document number/revision/issue date printed; page 3 copyright 2025, PDF ModDate 2025-07-16).
Excel export clips three strings on page 1: "1.2±0.0" (unclipped "1.2±0.05" in general Epson datasheet _b DOC011608043.pdf, PDF CreationDate 2019-06-18), "x10^-6 /yea" (year), and "*Do not design any circuit patterns in the" (shaded area); section 2 heading is misspelled "Specificatoins(characteristics)".
General datasheet _b headline bullet prints "2.05 x 1.25 x 0.6 mm", whereas its own drawing prints 1.2±0.05 (max 1.25) and 2.05±0.05; case.csv uses B1 solely for the unclipped body_along tolerance.
Ordering code on page 1 is X1A0000610006xx; xx packing codes are 01 (vinyl bag/tape cut), 11 (any qty/reel), 12 (250/reel), 14 (1000/reel), 00 (3000/reel), and 18 (5000/reel, recommended); packing left "-" because X1A0000610006 omits xx.
drive is 0.5 uW Max. in both GL (absolute max) and DL (characteristics); DL=0.1 uW appears only as the f_tol test condition at +25 C, not a TYP drive rating.
parabola is printed as -0.04 x 10^-6 / C^2 Max. (unit recorded as ppm per form, meaning ppm/C^2).
Other printed specs not in crystal form: T_stg -55 to +125 C, C1 6.4 fF Typ., L1 3.7 kH Typ., reference weight Typ. 5 mg, bottom pad inner gap 1.0 mm (not pitch).
Recommended footprint gives only pad size 0.7 x 1.4 mm and centre spacing 1.5 mm; land_outer (2.2) and land_inner (0.8) are not printed and left "-".
