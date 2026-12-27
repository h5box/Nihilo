UCC27282DRCR (VSON-10 DRC) includes an EN pin and ground-connected thermal pad; UCC27282DR (SOIC-8 D) omits both (p3).
HO abs max (p4) is VHS-0.3 to VHB+0.3 V (only lower HS reference fits one counts_from row); <100 ns pulses allow LO -2 V, HO VHS-2 V, HS -14 V abs max and -12 V operating.
ESD HBM is 2000 V overall, except footnote (3) p4 limits pins HS, HB, and HO to 500 V HBM, so 500 V is recorded as the lowest rating.
Recommended operating bounds (Table 6.3, p4) relative to other pins are omitted as `-`: EN/HI/LI/LO max VDD+0.3 V, HO VHS to VHB+0.3 V, HB VHS+5.5 to VHS+16 V (footnote (1): VHB-HS < 16 V).
EN, HI, and LI are specified as rising/falling thresholds (p5), so entered under input_rise / input_fall; IDD when disabled (EN=0) is 7.0 uA typ (p5).
DRC0010J thermal pad (p41-42) has two protruding tabs on top and bottom reaching 3.4 mm on the land pattern; recorded main body 2.4 mm (1.65 x 2.4 mm).
p6 also prints rise/fall time at CLOAD=0.1 uF (30%-70%: 0.33/0.6 us rise, 0.23/0.6 us fall) and bootstrap diode turnoff time 50 ns typ; HS slew rate 50 V/ns max (p4).
p29 also lists -40 to 140 C variants (DRG4, DRCTG4, DRMR) and tube/small-reel variants (D, DRCT); requested DRCR and DR are both -40 to 125 C.
