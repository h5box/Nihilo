SLVSAU6I (May 2026) is shared by TPS20xxC and TPS20xxC-2; TPS2051CDBVR (0.5 A) and TPS2065CDBVR (1 A) are both active-high EN, output-discharge (RPD), SOT-23-5 (DBV) parts.
source.csv includes 905X0205100 (p. 27, DBV-5, marking VBYQ, Op temp -40 to 85 C, reel 3000); .A, .B, and G4 plating variants are omitted; TPS2065C-2 lacks output discharge.
pins.csv names pad 4 EN for these active-high parts; Table 5-2 prints EN/EN-bar for the family (and its description mentions only logic high).
ambient is -40C..125C from Op temp (p. 28) per forms.md, though p. 1 Features says -40C to 85C, §6.3 fn. 1 mentions 85 C derating, and §6.6 tests -40C <= (TJ, TA) <= 85C.
AMR IN-to-OUT is -6 V to 6 V (p. 5), TJ AMR is internally limited; momentary VIN transients to 6.5 V are permitted and OUT undershoot must stay <1.5 V for 10 us (p. 18).
ESD also gives CDM +-500 V, IEC 61000-4-2 contact +-8000 V and air-gap +-15000 V (p. 5).
theta-ja and theta_jb use DBV column (2) (0.5 A or 1 A); custom-board RthetaJACustom is 139.3 C/W (p. 6).
§6.6 (VIN=5V, p. 7) vs §6.7 (4.5..5.5V, p. 8) conflict on ISE typ (60 vs 65 uA) and 0.5-A RDS(on) typ (97 mohm at 25 C vs 96 mohm over -40..85 C); §6.6 maxes are lower (RDS(on) 110/130 mohm, ISD 2 uA, ISE 85 uA).
Ilkg applies only to TPS20xxC-2 (no discharge), so leakage is -; IREV is 0.2 uA typ / 20 uA max (VOUT=5.5V, VIN=0V, p. 8). IOS is a flat limit (no peaking IOC); RPD uses VIN=5V (VIN=4V line is 350/560/1200 ohm, p. 8).
§6.7 also gives EN rising threshold 1/1.45/2 V and hysteresis 0.07/0.13/0.2 V (p. 8); enable must not be left open (p. 15). tON/tOFF include tR/tF (p. 9); thermal shutdown is 155 C min when not in current limit (p. 8); tIOS and hystereses are reference-only; input_capacitor is 0.1 uF or greater (1-22 uF for long cables; output 120 uF min/150 uF typ USB or 10 uF ceramic min, p. 18).
