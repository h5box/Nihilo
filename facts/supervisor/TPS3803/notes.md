TPS3803-01DCKR (adjustable SENSE, pad 5) and TPS3803G15DCKR (fixed VDD 1.40 V typ, pad 5 NC) share SLVS392A with TPS3805H33DCKR (dual detector, push-pull output, listed in source.csv only; .B plating variants omitted).
source.csv: Packaging table (p12) prints Op temp as `-` for TPS3803G15DCKR, while TPS3803G15DCKR.B, p2, and p5 give -40C to +85C.
limits.csv: AMR gives VDD max +7 V with no negative bound (only "All other pins" gives -0.3 V to +7 V); continuous 7 V is limited to 1000 h (footnote 2, p5).
limits.csv: Recommended operating input voltage max is VDD + 0.3 V (high left `-`); no RthetaJA, TJ, or ESD HBM rating is printed (only 2.6 mW/C derating above 25C, Tstg -65C..150C, generic ESD notice).
limits.csv: RESET `max` is 2 mA from the VOL test line at VDD = 3.3 V (p6), not AMR IOL (+5 mA, p5).
values.csv: Voltage detector without delay pin or fixed reset timeout; `delay` uses tPLH (5 us typ, 100 us max, p6) and `glitch` uses tw (5.5 us min, p6; tPHL is 5 us typ, 100 us max), at RL = 1 Mohm, CL = 50 pF.
values.csv: `valid_from` is 1.0 V in MIN column (VIT <= 1.5 V, TA = 25C, p6; VOL(max) = 0.2 V, IOL = 50 uA, tr(VDD) >= 15 us/V); p1 description says 0.8 V (which p6 assigns to VIT > 1.5 V).
values.csv: `output_low` takes the first VOL line (VDD = 1.5 V, IOL = 1.0 mA); 3.3 V / 2 mA and 6 V / 3 mA also give 0.3 V max. Also printed: II (+/-25 nA), IOH open-drain leakage (300 nA max), CI (1 pF typ), 0.1 uF bypass cap recommended (p6).
case.csv: DCK0005A (p16, rev G, 11/2024) notes an optional support pin (0.15 x 0.1 mm ref) between pins 4 and 5 (Note 4); lead width does not comply with JEDEC MO-203 (Note 5).
values.csv: All `inputs` items are `-` (no logic `input` pins on either part; no MR/WDI). `SENSE` on TPS3803-01DCKR is an `analog` comparator (II +/-25 nA, p6), excluded per supervisor rule.
