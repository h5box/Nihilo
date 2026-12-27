Rev. M (SCES308M, Nov 2026) updated RthJA for DBV (SOT-23-6) from 165 C/W to 225.5 C/W (p. 5, p. 15). No Ptot (watts) or TJ(max) is in Sec. 5.1 (only Tstg -65 to 150 C; p. 12 caution cites a missing TJ(max)).
Addendum (p. 18, 11-Mar-2026) omits .B/G4 variants (DBVR.B, DBVRG4, DBVRG4.B) and non-DBV packages (DCK, DRY, DSF, YZP) per Section 2.
Fig. 4-1 caption (p. 3) misprints "5-Pin SC70, SOT-23"; diagram and Table 4-1 show 6 pins. 1Y/2Y are open-drain (no VOH).
Sec. 5.1 clamp/continuous currents (p. 4): IIK -50 mA, IOK -50 mA, IO +/-50 mA, VCC/GND +/-100 mA. ESD CDM is +1000 V (p. 4).
max for 1Y/2Y is 24 mA (largest IOL at VCC=3V, p. 4; 16 mA also listed at 3 V, 32 mA at 4.5 V).
output_low and delay use the widest temperature range (-40 C to 125 C, Sec. 5.5 p. 5 and Sec. 5.7 p. 6; Sec. 5.6 -40 C to 85 C tpd max is 8.6/4.4/3.7/2.9 ns).
above_supply is yes (inputs accept up to 5.5 V regardless of VCC, Sec. 5.3 p. 4 and Sec. 7.3.5 p. 10).
theta_jb is RthJB = 138.2 C/W (p. 5); RthJC(top) = 155.0 C/W is not put in theta_jc_bottom.
DBV0006A land pattern (p. 35, 4214840/G) gives land_centres (2.6), land_length (1.1), land_width (0.6), land_pitch (0.95); outer/inner not printed.
DBV0006A outline (p. 34) Note 4: leads 1-3 may be wider than leads 4-6; p. 1 Package Information prints nominal body 2.9x1.6 mm vs drawing 2.75-3.05 x 1.45-1.75 mm.
