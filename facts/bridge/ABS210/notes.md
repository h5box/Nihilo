Source is Diodes Incorporated DS39047 Rev. 3 - 2 (March 2017) from LCSC (C513287); diodes.com is blocked and Mouser returned HTML.
amps (2.0 A at TA=+50C) and theta-ja (62.5 C/W, per element) use Note 6 FR-4 board (1"x1", 2oz, 0.56"x0.73" copper pad); Note 5 board (0.1"x0.15" pad) is only in Fig. 1.
For capacitive load, derate output current by 20% (p.2 Maximum Ratings header).
watts and recovery are not given in the datasheet; source.csv ambient is - because p.2 specifies TJ, TSTG (-55 to +150 C), not TA.
reverse leakage specifies TA=+25C and TA=+125C with short-duration pulse test (Note 7), entered under tj to match forms.md condition key.
case.csv height is - because SOPA-4 drawing prints body thickness A2 (1.20..1.50 mm) and standoff A1 (0.20 mm max.) separately without overall height A; lead_length is not printed (lead thickness c is 0.15..0.25 mm).
land_centres and land_inner are - because only Y1 (6.90 mm), Y (1.45 mm), C (4.00 mm), X (1.00 mm), and X1 (5.00 mm) are printed.
