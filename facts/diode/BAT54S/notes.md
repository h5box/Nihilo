Datasheet covers BAT54SL (BAT54SLT1/D, Rev. 18, May 2021); SBAT54SLT1G is the AEC-Q101/PPAP S-prefix orderable in the same SOT-23 package.
Embedded mechanical outline on pp. 4-5 is 98ASB42226B / CASE 318 Issue AV (DATE 01 DEC 2026), SOT-23-3 (TO-236-3).
source.csv ambient and limits.csv theta-ja and esd-hbm are `-` (not printed); PF derates at 1.8 mW/C above TA = 25 C, Tstg = -55 to +150 C.
peak-amps uses 600 mA (tp < 10 msec, nearest to 10 ms); surge_time puts 10 ms in `most` for `< 10 msec`. Also printed: IFSM = 1.0 A (1 s square pulse) and IFRM = 300 mA (1 s, 66% duty).
amps_temperature is 25 C (where=ambient) from the MAXIMUM RATINGS (TA = 25 C unless otherwise noted) header; no IF derating curve is given.
forward_curve at IF = 200 mA (1x amps) is `-` because Figure 2 stops at 100 mA. At 100 mA, 25 C, Figure 2 reads ~0.46 V vs 0.52 V typ in the p. 2 table.
reverse_curve uses TA = 85 C as the curve nearest to 100 C (Figure 3 plots 25, 55, 85, 125, 150 C) at VR = 6 V (1/5 of 30 V).
case.csv pitch is 0.95 mm from `0.95 PITCH` on the footprint (SOT-23 rule); Case 318 table prints e = 1.78/1.90/2.04 mm between pins 1 and 2 (L1 = 0.35/0.54/0.69, A1 = 0.01/0.06/0.10, c = 0.08/0.14/0.20, T = 0-10 deg).
