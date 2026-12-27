Rev D history (p2) states `VLIN` AMR changed to -60..60 V, yet p5 prints -45..45 V (matching p1 ±45 V); p1 schematics also show 200 pF (commander) vs 220 pF (responder) despite Rev D history changing both to 220 pF.
`esd-bus` is `-`: IEC 61000-4-2 has no printed rating (only listed on p31); Section 7.3 (`ESD Ratings - IEC`, p5) prints ISO 10605 per IEC 62228-3 contact ±8000 V and SAEJ2962-1 contact ±8000 V / air-gap ±25000 V.
`esd-hbm` uses the lowest pin rating: ±4000 V for TXD/RXD/EN (p5), rather than the p1 headline ±8 kV (which applies only to LIN and VSUP).
`data_rate` records LIN transmit max (20 kbit/s, p8 footnote 1 and 20 kbps duty-cycle conditions; also p1/p25); receiver supports up to 100 kbit/s (p1, p21; >100 kbps on p22).
`dominant` records the only line printed in V (max 1.2 V for 4 V <= VSUP < 7 V, p7, no external load); for 7 V to 36 V it is max 0.2xVSUP.
`current_standby` follows strict Rule 6d using the first printed Standby Mode row (bus dominant, `RLIN > 500 ohm`, `CLIN < 10 nF`: 1 mA typ, 2.1 mA max, p6); the unloaded bus-recessive row below it is 10 uA typ, 30 uA max (more useful for idle standby power).
`current_sleep` follows Rule 6d with the first printed row (4.0 V < VSUP <= 14 V: 8 uA typ, 12 uA max, p6); for 14 V < VSUP <= 36 V it is 20 uA max.
`LIN` has no rated output current so `max` is `-` (`IBUS_LIM` is 40..200 mA limiting current, p7); `RXD` `max` uses `IOL` min 1.5 mA (p6).
`TXD` and `EN` `VIH` print max 5.5 V (p6, p7) while `VLOGIC` recommended max is 5.25 V (p6); `EN` hysteresis `VIT` is 50 mV typ, 500 mV max (p7). `IILG` is specified only at low input level (-5 to 5 uA).
`TLIN1029DRQ1` and `TLIN1029DQ1` (SOIC-8) appear in the p33 addendum, whereas the p35-36 tape-and-reel tables list only DRB (VSON-8) parts.
