Main datasheet is Maxim Integrated 19-0740 Rev 1 (2/15), 18 PDF pages (p. 18 is an appended Mouser distributor page); analog.com lists a newer Rev 3 (8/24) which refuses automated downloads.
source.csv: p. 1 Ordering Information prints MAX13487EESA+ and MAX13488EESA+ without +T or packing quantity; MAX13487EESA+T and MAX13488EESA+T appear only on Mouser p. 18, so packing is `-`.
limits.csv: Absolute Maximum Ratings (p. 2) omit a lower limit for VCC and any voltage limit for RO.
limits.csv: esd-bus is `-` because p. 3 specifies IEC 61000-4-2 Air Gap Discharge (±15 kV, MAX13487E only), not contact discharge; esd-hbm takes the lowest pin rating: ±2 kV (all other pins) vs ±15 kV (A, B).
limits.csv: Continuous power dissipation is 471 mW at TA = +70 °C (derate 5.9 mW/°C above +70 °C); watts at 25 °C and theta-ja are not printed and left `-`.
limits.csv: max for RO is the VOL test current 1 mA (VOH uses 1.6 mA; IOSR is ±7 to ±95 mA, p. 2).
values.csv: driver_common typ is printed as formula VCC/2 (left `-`); driver_short uses IOSD (50 to 250 mA), with foldback IOSDF = 20 mA min / -20 mA max (p. 2).
values.csv: driver_enable is `-` (AutoDirection has no DE pin; shutdown enable tDZH(SHDN)/tDZL(SHDN) is 5.5 µs max, p. 3); p. 2 prints one VTH row (-200 to +200 mV) placed in receiver_rise with receiver_fall `-`; idle_high is no (external A pull-up and B pull-down required, p. 12).
values.csv: bus_current at vbus=-7V is printed as -200 µA in MIN and written without sign as most 200 uA; current_both (4.5 mA max) is at nSHDN=1, nRE=0, no load with no separate receiver-only current; no thermal shutdown is specified.
values.csv/case.csv: input_pull is up for DI/nRE (hot-swap pull-up latches off once pulled low; text p. 12 says 1 mA/100 µA, text p. 13 says 1.5 mA/500 µA, Fig. 9 shows 500 µA/100 µA); land pattern 90-0096 (p. 16) was only found on excluded aggregator sites, so land_* are `-`.
