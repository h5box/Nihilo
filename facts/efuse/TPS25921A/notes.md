IN abs max 10 ms transient is 22 V (p3); SS max sink current is 5 mA (p3); CDM ESD is +-500 V (p3).
amps (1.6 A) comes from p1 adjustable current limit (0.4 A to 1.6 A); Recommended Operating Conditions lists no current.
ambient (-40..85 C) comes from p32 Op temp; p4 lists only TJ (-40..125 C), and p3 TJ abs max is Internally Limited.
on_ohms table typ is 87 mohm (p5, -40..125 C max 135 mohm; -40..85 C max 120 mohm); p1 headline states 90 mohm typ.
I_LIMIT is linear, not K/R: I_LIMIT = 10.73e-3 * R_ILIM - 0.018 A with R in kohm (p14); 95.3 kohm combines 25 C typ with full-temp min/max.
I_FASTRIP = 0.0142 * R_ILIM + 0.36 A with R in kohm (p5, p15), so fast_trip is -; p5 also tabulates IOS foldback limit at 12 V drop.
TPS25921A auto-retries after TSD (150 ms at 12 V, 100 ms at 4.5 V, p6); TPS25921L latches off until ENUV < V_ENF_RST (0.5/0.61/0.8 V, p5).
slope_open uses p6 t_SS (0.2/0.26/0.33 ms, C_SS=open, V_OUT=11 V, C_OUT=2.2 uF); p14 text states ~50 V/ms; GAIN_SS is 4.86 (p5) vs 4.8x (p12)/4.85 (p14).
lockout_fall (4.03 V) appears only in the p12 block diagram, not the p5 table; V_OVPR is 1.39 V typ (p5/p13) vs 1.40 V in p20 example.
reverse=diode from p12 block diagram (body diode OUT to IN; also p1/p18/p29). TI .A and G4 plating suffixes on p32 are omitted.
