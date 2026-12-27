Two authentic Molex documents: web-generated datasheet 1050170001 (09/18/2019, Distrelec; no doc number/rev) and Sales Drawing SD-105017-001 Rev F (2012/12/10, Promelec CDN).
PS-105017-001-001 and PK-105017-001-001 were not openly downloadable off molex.com, so contact_ohms, withstand, and reel quantity (packing) are -.
SD-105017-001 sheet 2 (B2) draws 105017-1001 (flangeless variant, different body/housing) and is omitted from source.csv.
amps is 1.0A (minimum per-contact rating: signal contacts 1.0A, power contacts 1.8A, p.1); volts is 30V AC (RMS) (p.2). UL E107635 (p.1) gives no separate norm rating table, so ratings is -.
mount is surface for the 5 signal contacts; shell has 4 through-hole legs (M1-M4) and 2 SMT tabs (M5-M6), all listed as SHELL passive (bottom-mount PCB layout viewed from above, opening down, PIN 1 left).
cycles is most=10000 because p.1 prints "Durability (mating cycles max): 10000".
edge=4.125 mm is summed from B1 PCB layout (1.45 + 2.00 + 1.35/2, pins 1-5 centerline to PCB edge); connector front interface overhangs PCB edge by 0.70 mm.
lands.csv M3/M4 use slot centerline x=+/-3.50 mm (7.00 spacing); copper spans +/-2.30..+/-4.10 mm (width=1.80, offset 0.30 mm inward from slot center, outer corners R0.50). Origin y=0 is PCB edge, x=0 is PIN 3.
case.csv height is 2.45 +/- 0.15 mm (body height; flared flange lip is 2.9 REF, 0.4 REF forward overhang, B1). body_along is 7.50 +/- 0.20 (8.0 REF across side bumps). leads_down is 0.60 +/- 0.13 (TH shell leg depth, B1).
