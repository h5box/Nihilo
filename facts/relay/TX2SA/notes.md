Used official Panasonic Industry catalog ASCTB18E 202204 (15 pages) from mediap.industry.panasonic.eu; PDF page numbers are 1 higher than printed page numbers.
source.csv lists all printed full non-Japanese single-side-stable TX2SA-* Type Nos. (tube 40 on p.3, reel 500 `-Z` on p.4); `-X`/`-W`/`-Y` packing suffixes and `-1` AgPd contact variants are omitted per forms.md s.2 key rule. Japanese-market Part No. for TX2SA-5V is ATX209SA (ATX209SAZ for reel Z).
48 V variants have ambient -40C..70C (1.5..24 V are -40C..85C; allowable temperature at standard packing condition is -40C..70C, p.5). Note: 48 V coil also uses 270 mW / 120% max allowable voltage (p.4).
Coil resistance on p.4 is 178 ohm +-10% at 20 C (copied as typical 178 ohm, not computed). Rated operating current for 5 V coil: 28.1 mA +-10% at 20 C.
switch_ac is taken from UL/C-UL E43149 table on p.9 (0.5 A 125 V AC resistive, 100k ops, 40 C); p.5 Specifications table gives no AC rating ("please inquire our sales office"). p.9 also lists 0.3 A 110 V DC resistive.
Max switching power is 60 W (DC), Ag+Au clad standard contact (p.5). Electrical life at 1 A 30 V DC resistive is Min. 500,000 ops (p.5).
Breakdown voltage: 1,000 Vrms between open contacts / contact sets, 2,000 Vrms between contact and coil (1 min, p.5).
case.csv external dimensions without explicit tolerance (15, 7.4, 8.4, 2.54, 0.5) are recorded as typical; drawing notes General tolerance: +-0.3 mm (p.8).
lands.csv uses TOP VIEW (p.8) with pad 1 (COIL1, +) at (0,0); pad pattern tolerance is +-0.1 mm. Case center relative to pad 1: case_x = 15/2 - 1.15 = 6.35 mm (also midpoint of pins 3 and 4: (5.08 + 7.62)/2), case_y = 7.24/2 = 3.62 mm.
