Official International Rectifier (now Infineon) datasheet dated March 5, 2015, mirrored on RS Online; no document number or revision letter is printed (revision history date 03/05/2015 on p11).
Orderable variants in D2Pak-7PIN: IRFS7530TRL7PP (Tape and Reel Left, 800) and IRFS7530-7PPbF (Tube, 50); no ambient operating range table is printed (TJ/TSTG = -55C..175C).
Pinout from p1 D2Pak 7 Pin photo and p9 outline: 1=G, 2=S, 3=S, 5=S, 6=S, 7=S, EP=D (center stub pin 4 is cut short and belongs to the exposed drain tab EP).
Absolute Maximum Ratings on p2 give ID and PD only at TC=25C (338A silicon limited / 240A wire-bond limited / 375W), not at TA=25C, so limits.csv amps and watts are left -; silicon/package limits are recorded in case_amps and case_amps_package.
VDS is not listed under Absolute Maximum Ratings on p2; 60V comes from Static V(BR)DSS min (p2) and the p1 summary box (VDSS=60V).
Additional datasheet values not in values.csv: EAS = 526mJ (L=105uH, IAS=100A) and 1029mJ (L=1mH, IAS=45A) on p2; body diode trr = 48ns typ (25C) / 50ns typ (125C), Qrr = 72nC typ (25C) / 83nC typ (125C), IRRM = 2.5A typ (25C) on p3; Rg(int) = 2.2 ohm typ on p2.
No recommended land pattern is shown in this datasheet (nor in referenced AN-994, which only gives 3-lead D2-Pak thermal data), so lands.csv is omitted and land_* fields are -.
Package outline p9 conforms to JEDEC TO-263CB except E, E1, D1; controlling dimension is inch, mm values printed beside them are copied directly; tab_length uses L1 max (1.68mm), below_across/below_along use D1/E1.
