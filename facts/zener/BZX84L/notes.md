watts (250 mW) and theta-ja (500 C/W) on p. 2 are for the FR-5 board (Note 1: 1.0 x 0.75 x 0.62 in., likely a typo for 0.062 in. thickness); p. 2 also lists an Alumina substrate (Note 2: 0.4 x 0.3 x 0.024 in., smaller area) rated 300 mW / 417 C/W. FR-5 is used as the only board, first row, and matching the p. 1 headline.
IZM (amps) is not printed in this datasheet, so -.
ambient in source.csv is - (p. 2 gives TJ, Tstg = -65 to +150 C, with no separate ambient operating range).
esd-hbm is stated on p. 1 as Class 3 (> 16 kV per Human Body Model) and entered as 16kV.
knee uses ZZT2 at IZT2 = 1 mA (600 ohm for 3V3, 150 ohm for 12V); p. 3 labels it ZZT2 rather than ZZK and also tabulates VZ2/VZ3 and ZZT3 at IZT3 = 20 mA (40 ohm for 3V3, 10 ohm for 12V). Note 3 states VZ is measured with a pulse test current at TA = 25 C.
drift header on p. 3 prints mV/k (kelvin interval equals C); capacitance is Max. per the p. 2 legend, so it is placed in most.
source.csv lists all 37 C-series rows (p. 3) and 17 B-series rows (p. 4), expanding the 9 LT1/T3G rows and BZX84B9V1LT1G, T3G into LT1G (reel 3000) and LT3G (reel 10000) per p. 7; B-series differs gives the tighter zener min..max range. Generic p. 7 keys (SZBZX84..., -NC Under Development, unprinted LT3G) are omitted.
Dates: p. 1 footer prints November, 2026 (Rev. 24), p. 8 revision history prints 11/18/2026, and p. 9 mechanical outline (CASE 318 Issue AV, 98ASB42226B) prints 01 DEC 2026.
Pinout is Style 8 (pp. 1, 3, 10): pin 1 = A, pin 2 = NC, pin 3 = K (reversed from default diode pad 1 = K). pitch = 0.95 mm from the footprint (table e = 1.90 nom is 2x pitch); lead_length uses L (foot length), not L1.
