Source is Nexperia BZX384_SER Rev. 4 (1 January 2023) from static.chipdip.ru (PDF footer notes Arrow.com mirror); packing suffix `,115` and packing quantity are not printed in the PDF.
Table 4 (p.3) prints all 111 full type numbers (A/B/C tolerance grades, 2.4-75 V E24); the other 108 types are listed in source.csv without packing suffix.
Table 5 (p.4) gives no continuous Zener current IZM (`amps=-`), no ESD rating (`esd-hbm=-`), and no minimum Tj (only max 150 C); Tamb and Tstg are -65..150 C (limiting values, used for source.csv `ambient`).
Other ratings not in form: IF max 250 mA, PZSM max 40 W (100 us square wave), Rth(j-sp) max 110 K/W (p.4).
Tables 8-9 (pp.5-7) list non-repetitive peak reverse current IZSM (tp=100 us square wave): 6.0 A (3V3), 6.0 A (5V1), 2.5 A (12 V); excluded from `amps`.
Table 8 prints VZ Min and Max only (no Typ column); `typical` holds the nominal voltage (3.3, 5.1, 12 V). Footnote [1] for Cd (f=1 MHz, VR=0 V) is printed on p.6.
Table 7 (p.4) has a second forward voltage line (IF=100 mA, max 1.1 V); `forward` holds the first line (IF=10 mA, max 0.9 V).
Fig. 12 reflow footprint (p.11): copper solder lands are 0.6 x 0.6 mm (0.5 x 0.5 mm is solder paste); 3.05, 2.1, 1.65, 0.95 mm mark the occupied area, not copper. Fig. 13 wave footprint is also on p.11 (centres 2.9, pad 1.5 x 1.2 mm).
Fig. 11 (p.10) dimensions 0.15..0.45 mm cover the lead foot (tip to bend tangent, near body edge); lead thickness is 0.10..0.25 mm.
