Genuine Infineon Rev. 2.4 (2020-11-20, 13 pp) from Farnell (4013649.pdf); LCSC C501507 serves older Rev. 2.3 (2019-10-31); infineon.com is blocked per README.
Ordering suffix ATMA1 and reel packing qty are not printed. No datasheet document number is printed (document is -); Fig. 1 (p.10) is Z8B00003332 Rev. 07 (06.06.2019).
Table 2 (p.3) omits VDS; volts=80V comes from Table 1 (p.1) (V(BR)DSS min 80 V in Table 4, p.4). Thermal values printed in K/W are written as C/W.
Table 2 (p.3) misprints TC=25 C on the ID=22 A row citing RthJA=50 K/W; the section header states at TA=25 C, so 22A is recorded as amps (40x40x1.5 mm FR4, 6 cm2 copper, 70 um thick).
RthJC bottom is 0.5 typ / 0.9 max K/W (theta_jc); RthJC top is 20 K/W max. case_amps (161 A) is at TC=25 C. Tj, Tstg is -55 C to 150 C (source.csv ambient is -).
Table 6 (p.4) also lists Qg(sync)=52 nC typ at VDS=0.1 V, VGS=0..10 V. Table 4 gfs uses |VDS|>2|ID|RDS(on)max.
PG-TDSON-8 merges pins 5-8 into exposed drain pad EP (pads=9); lead_length uses L (0.45..0.71 mm, pins 1-4), drain finger M is 0.45..0.69 mm.
Fig. 2 (p.11) is solder-mask-defined: copper extends slightly past the dimensioned mask openings with no separate copper dimensions; land_* copies printed pad openings (0.925, 0.5, 4.455, pitch 1.27). Drain pad width is not printed (land_below_along is -).
No gate protection diode is shown on p.1 or named in the text (gate_diode=no). Fig. 2 p.11 heading has a PDF font encoding glitch.
