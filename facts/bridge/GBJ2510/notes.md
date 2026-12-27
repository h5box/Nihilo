Source is Diodes DS21221 Rev.11 - 2 (May 2025, 5 pp.) from kazus.run mirror (`diodes.com` skipped; `static6.arrow.com` timed out).
`amps` and `amps_temperature` are `-`: no table or text gives current without heatsink (Max Ratings p2 gives only 25 A with heatsink).
Likely misprint on p2: `IF(AV)` prints `with Heatsink (Note 4) @ TJ = +150°C`, contradicting Fig. 1 (p3), which holds 25 A up to `TC = 100°C` and derates to 0 A at 150°C (Rev.9 - 2 printed `@ TC = 100°C`).
Fig. 1 (p3) curve `without heatsink` shows ~4.2 A up to `TC = 100°C` (curve ignored per rule 3); Rev.11 - 2 omits `VR(RMS)` (700 V in Rev.9 - 2) and changes `TJ`/`TSTG` min from -65C to -55C.
`RθJC` is 1.0 C/W typ per element (p2 Note 4, 250x250x20 mm Al plate heatsink); `watts` and `theta-ja` are not given.
Also on p2: `I2t` = 510 A2s (t = 8.3 ms), `VB` min = 1000 V (`IR` = 10 uA, `TJ` = 25C); p1 lists 2500 VRMS dielectric strength and #6 screw mounting (5.0 in-lbs max, hole `N` = 3.10..3.40 mm).
Pins are unnumbered on the drawing; numbered 1-4 left-to-right on the marked front with chamfer at upper-left (`+`, `~`, `~`, `-`); pitch is unequal (`G` = 9.80..10.20 mm for 1-2, `E` = 7.30..7.70 mm for 2-3 and 3-4) and no land pattern / `lands.csv` is given.
In p4 GBJ drawing, `lead_width` uses `I` (0.90..1.10 mm, lower pin); upper shoulder `J` is 2.30..2.70 mm (`D` = 3.80..4.20 mm), lead thickness `R` is 0.60..0.80 mm, and `H` (2.00..2.40 mm) has arrows floating outside the narrow pin.
`body_across` uses overall thickness `L` (4.40..4.80 mm); upper body thickness `M` is 3.40..3.80 mm, hole center height `S` is 10.80..11.20 mm, back-to-lead offset `P` is 2.50..2.90 mm.
