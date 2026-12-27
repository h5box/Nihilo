Preliminary Specification AN_SY8205 Rev. 0.4 (no date printed); mirrored at static.chipdip.ru (same rev as X-On copy, minus ad page).
Only SY8205FCC (SO8E) is in source.csv; DFN4x3-12 SY8205DNC is a different case. No packing info printed. DFN/SO8E slashes use SO8E (PD=3.3W, theta-JA=30C/W, theta-JC=10C/W); Note 2 cites JEDEC 51-3 single-layer board and misprints DFN3x3-12.
SO8E pins 7,8 are labeled VIN on the p.3 diagram and PVIN in the pin table (used PVIN per forms.md). SVIN and PG exist only on DFN4x3-12, so good_rise/good_fall are - (p.3/p.9 note PG 90% threshold).
BS has both 33V to GND and BS-LX 4V (p.4), recorded as absolute and over-supply (counts_from LX). p.4 misprints theta-JC as 18°/10C/W and Abs Max junction as single value 125°C.
EN contradiction: p.3 says "accurate 1.2V rising threshold"; p.5 EC table lists "EN falling threshold" VENL 1.1/1.2/1.3V and VEN,HYS 0.1V; p.8 says low <1.2V, high >1.3V. Copied VENL to enable_fall and p.3 1.2V to enable_rise.
Features (p.1) claim 6A peak load current, but EC table only gives Bottom FET Current Limit >=5A (low_limit), so high_limit is -. VCC external DC load <=20mA (p.9).
Control named "instant PWM architecture" / "proprietary PWM control" (not a forms.md word, so control=-). Light load only states "pseudo-constant frequency: 500kHz at heavy loads" (light_load=-). Short circuit uses foldback (p.1); p.8 also mentions cycle-by-cycle limiting.
No inductor value is printed anywhere (only formula and DCR<10mohm, p.8). CIN is >=10uF (p.3) / 10uF recommended (p.8); COUT is >47uF (p.8; p.5 EC uses 47uF at VOUT=5V).
p.11 SO8E outline omits bottom EP dimensions (only Recommended Pad Layout gives 3.20x2.55 mm). Font glitches shift digits on p.11 ("5.40", "1.55", "3.80-4.00", "5.80-6.20", "0.00-0.25" standoff, "1.30-1.60" body height).
p.11 pad layout 5.40 mm is center-to-center (land_centres), not outer span. Thermal shutdown 160C / 20C hysteresis (p.5) exceeds abs max TJ 125C.
