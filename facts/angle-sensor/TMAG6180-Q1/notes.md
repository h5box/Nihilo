Third reading from TI SLYS037A (rev A, March 2024; 37 PDF pages including packaging addendum).
TMAG6180EDGKRQ1.B (p31) omitted as plating-only suffix per forms.md s2; only TMAG6180EDGKRQ1 listed.
Q0 and Q1 are open-drain (Table 4-1 p3); max is 1mA from VOL_Q test current (p5), while abs max IOUT is 10mA (p4).
turn = 360 deg: integrated X/Y Hall outputs Q0/Q1 extend unambiguous angle range to 360 deg (p1, p8, p13, p27-28); AMR SIN/COS outputs alone have a 180 deg electrical period (2 periods per 360 deg, p11).
output_low and output_high = -: Table 5.5 gives single-ended pk-pk Vout (57-67.5 %VCC at 3.3V, 55-65 %VCC at 5.5V) and VCM (48-52 %VCC), not min/max; 10% and 90% VCC in Fig 6-4 (p11) are diagnostic fault bands.
linearity uses first printed row ANG_ERR_DYN_SE at 3.3V (0.1 typ, 0.35 max deg, p6); p1 highlights ANG_ERR_DYN_DE (0.4 max at 3.3V, 0.56 max at 5.5V).
field = 20mT min only from Table 5.3 (p4); p1 features also give 20mT to 1T. delay = 1.6us (tdel_amr, p6); Hall tPD_HALL is 10us (p5, p6).
die_depth = 0.175/0.24/0.305 mm from 0.24 mm +/- 0.065 mm (Fig 6-2, p10). tagc_update (1s, p5) is AGC interval, not output update rate.
Unrecorded specs: Rout 55 ohm, VCC_UV 2.45/2.65 V, VCC_OV 5.9/6.36 V, VOL_Q 0.4 V max (p5), BW_3dB_amr 100 kHz (p6), RthetaJC(top) 57.8 C/W (p4, not bottom).
DGK0008A drawing p34 labels span 5.05/4.75 TYP (recorded as 4.75..5.05); land pattern values on p35 are parenthesized reference values (typical).
