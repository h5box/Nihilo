Original release July 2023 (SLVSFV5C revised July 2025); Addendum p56 (7-Nov-2025) omits DRV8262DDWR.A (.A plating variant) and DRV8262DDVR (top-side PowerPAD DDV package, different case).
Dual H-bridge pin names used (Fig 4-3, p4); EP tied to system GND (p42). DECAY (tri-level) and TOFF (quad-level) marked `analog` as set pins.
`amps` is 5A RMS dual H-bridge DDW (p8; single H-bridge DDW is 10A RMS; Table 5-1 simulated DC is 2.2-4.9A at 85C). `peak-amps` is `-` (Sec 5.1 p7 says "Internally Limited"; p1 headline lists 8A/16A peak for DDW).
`nFAULT` abs max voltage assumed covered by "Control pin voltage" (-0.3 to 5.75V, p7); `max` is 5mA VOL test current (p9; abs max 10mA, p7). Transient OUTx 100ns is -3V to VM+3V; PGNDx to GND is +/-0.5V DC (+/-2.5V <1us).
`mirror_ratio` is 212 uA/A (Table 5.5 p10 and Eq 3 p22); Fig 6-7 (p22) shows 200 uA/A.
`off_time` uses first row TOFF=0 (7us, p10; 16/24/32us selectable). `supply_current` uses first row (VCC=ext 5V: 5/8mA; VCC=DVDD is 8.5/13mA, p9).
`high_ohms`/`low_ohms` use dual H-bridge at Tj=25C (50/60 mohm; single H-bridge is 25/30 mohm, p10). `trip_current` is 8A min dual DDW (16A single DDW, p10).
MODE2 has internal 220 kohm pull-up (Table 5.5, p9) despite Fig 6-17 (p28) grouping MODE2 with the 200 kohm pull-down logic inputs (p27).
`lockout_*` uses VM UVLO (p10); VCC UVLO is 2.7-2.9V fall / 2.8-3.05V rise (p10). `diode_voltage` 1V (p33) and `pwm_most` 200kHz (p40) are from Sec 7.
`land_below_across`/`land_below_along` use outer copper metal pad (5.2 x 14 mm, dashed outline, Note 9, p63), not the solder-mask opening (3.8 x 8 mm).
