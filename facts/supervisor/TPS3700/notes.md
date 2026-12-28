Window voltage detector (two comparators, 400 mV internal ref): INA+ asserts OUTA low below VIT- and releases above VIT+; INB- asserts OUTB low above VIT+ and releases below VIT-.
max for OUTA/OUTB is 5 mA (VOL test current at highest supply VDD = 5 V, p6); abs max output terminal current is 40 mA (p5, also cited in Overview p10).
output_low records the first VOL line (VDD = 1.3 V, IO = 0.4 mA, max 250 mV, p6); VDD = 1.8 V / 3 mA and VDD = 5 V / 5 mA are also max 250 mV.
No reset timeout timer: delay uses tPLH (29 us NOM, p7) and glitch uses tPHL (18 us NOM, p7) at VDD = 5 V, 10 mV overdrive, RP = 10 kohm; p7 note 1 defines transitions at the inputs.
Start-up delay is 150 us typ / 450 us max (p6, note 2) after VDD exceeds 1.8 V; sec 7.4.1 (p12) still reads "at least 150 us" (inconsistent with Rev E change to 450 us max).
Transient immunity vs overdrive is also plotted in Fig 7 (p8); UVLO is 1.3 V min / 1.7 V max (VDD falling, p6).
valid_from uses V(POR) max 0.8 V (p6, lowest VDD where output is active; below UVLO OUTA is low and OUTB is Hi-Z).
TPS3700DDCR2 (same DDC package, Pin1 Quadrant Q2 vs Q3, marking PB4Q) and TPS3700DDCT (reel 250) are included; .A, G4, and WSON-6 (DSE) variants are omitted.
On p21 DDC (R-PDSO-G6) mechanical drawing, the basic pitch box overprints 0,95 over a stray 3; confirmed as 0.95 mm by land pattern and JEDEC MO-193 AA.
