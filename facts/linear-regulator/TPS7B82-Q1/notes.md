Datasheet SLVSDQ0K (Sept 2025) covers Grade 1 (DGN/DRV/KVU) and Grade 0 (PWP); Addendum is dated 22-Dec-2026. Both listed parts are Grade 1 HVSSOP-8 (DGN).
source.csv adds TPS7B8225QDGNRQ1 (same HVSSOP-8 case, differs=output_voltage=2.5V; .A plating variants and DRV/KVU/PWP packages omitted). source.csv ambient is -40C..150C from Addendum Op temp (Section 5.3 gives TA=-40..125C, TJ=-40..150C).
pins.csv has 8 leads + EP (Thermal pad, ground, numbered 9 on drawing DGN0008G).
IN abs max is 45 V (footnote 3 notes 45 V withstand for 200 ms). EN abs max high and operating high are VIN (over-supply=0V, counts_from=IN).
limits.csv esd-hbm is 2000 V (CDM is +-750 V corner pins 1,4,5,8 and +-500 V other pins, Section 5.2). No Ptot (watts) rating is printed.
values.csv uses part column because DGN output_tolerance (+-2% for 3.3V vs +-1.5% for 5V) and dropout differ by output voltage. quiescent_current, loaded_current, and load_regulation use the DGN rows (higher than DRV/KVU).
output_capacitor is 1..200 uF effective (Table 5.3; Section 5.5 uses a 10 uF ceramic test cap). input_capacitor is not required for stability (typical=10 uF from 10..22 uF recommendation, section 7.2.2.1).
reverse is `-` (no text states blocking or back-flow; Fig 6-2 draws a PMOS pass element with body diode). startup_time, enable_open, enable_ohms, enable_current are not printed.
case.csv HVSSOP-8 uses DGN0008G (p32-33, dated 11/2024). land_below_across/land_below_along use copper metal pad dimensions (2) x (3) mm (Note 9), not solder-mask opening (1.57) x (1.89) mm.
Section 5.3 output_esr range 0.001..5 ohm is specified at f=10 kHz. p1 Package Information lists 3 mm x 4.9 mm (body x span).
