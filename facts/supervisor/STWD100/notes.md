Pure watchdog timer (no voltage-supervisor reset threshold); threshold, threshold_rise, hysteresis, senses, and glitch are `-`.
VSTART (1.9/2.2/2.7 V, Table 4 p13) is the power-up timer startup voltage, not guaranteed nWDO validity, so valid_from is `-`.
delay holds tPW watchdog active time (140/210/280 ms, p13); STWD100xP has tPW = tWD = 3.4 ms (Fig 13 p18).
Table 2 (p11) gives VIO abs max -0.3 to VCC + 0.3 V, contradicting p5 Sec 3.2 / Fig 4 (p6), which show open-drain nWDO pulled up to 5 V (up to 6 V) with 3.3 V VCC.
max on nWDO is 3.2 mA from VOL test current at VCC >= 4.5 V (p12); at VCC >= 2.7 V it is 1.2 mA, and abs max IO is 20 mA (p11).
Table 4 (p12-13) also prints nWDO open-drain leakage +/-1 uA, WDI/nEN glitch rejection 100 ns typ, nEN min pulse 1 us, nEN-to-nWDO 200 ns typ, WDI-to-nWDO 150 ns typ; Features (p1) lists CDM 1000 V.
Table 7 (p17) says "Tape and reel" with no quantity (packing `-`); STWD100PYW83F is omitted because its case is SC70 (SOT323-5).
Automotive Y-grade variants share SOT23-5 and differ only in AEC-Q100 qualification (STWD100YxW has tWD min 5.1 ms vs 4.3 ms); no grade key exists for differs.
No thermal resistance (theta-ja, theta_jb, theta_jc_bottom), max junction temperature, or recommended land pattern is printed in DocID14134 Rev 11.
