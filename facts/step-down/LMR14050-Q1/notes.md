Only DDA (HSOIC-8) orderable numbers are listed in source.csv; WSON-10 (DPR) variants and .A plating suffixes are excluded per rules.
LMR14050SSQDDAQ1 and LMR14050SSQDDARQ1 add spread spectrum (FDITHER = ±6%, p6); differs uses `-; spread spectrum` because no spread-spectrum item exists in step-down.
Section 6.3.9 (p14) misprints LMR14020-Q1 and describes PGOOD, which exists only on WSON-10 (DPR), not SO-8 (DDA); good_rise and good_fall are `-`.
BOOT to SW (5.5V) and FB to GND (5.5V) use the DDA package ratings (p4, updated in Rev B from 6.5V/7V); DPR limits differ.
ambient (-40C..125C) comes from Op Temp on p27 (also AEC-Q100 grade 1 on p1); sections 5.3 and 5.5 specify junction temperature TJ.
input_capacitor uses 4.4uF (2x2.2uF) from the 5V design example (section 7.2.2.6, p20; plus 0.1uF HF bypass); the paragraph also notes 4.7uF to 10uF typical decoupling.
Typical-characteristic curve headers (p7, p8, p21) show L = 6.5uH, whereas the section 7.2 design example (p18) selects 8.2uH for vout=5V.
enable_fall is `-` (single VEN_TH row in section 5.5); EN hysteresis is current-based (IEN_HYS = 3.6uA, IEN_PIN = -1.0uA below and -4.6uA above threshold).
overload is foldback (frequency divided by 2/4/8 at 75%/50%/25% VFB, p15) on top of cycle-by-cycle peak current limit; frequency_range is RT mode 200-2500kHz (SYNC mode 250-2300kHz).
DDA land pattern (p34) uses a solder-mask-defined thermal pad: land_below_across/along take copper size 2.95/4.90mm (mask opening is 2.40/3.10mm); land_outer and land_inner are not printed.
