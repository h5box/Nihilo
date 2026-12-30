Package is TI DSG0008A (WSON-8, drawing 4218900/E 08/2022, p.46-47); addendum dated 10-Nov-2025.
In source.csv, p.3 rounds TPS25952x V_OVC from 3.87 V (p.7) to 3.8 V; TPS2595x5 also has QOD on pin 6 and VIN min 3.0 V.
Limits: OUT pulse <1 us min -1.2 V (p.5); amps is 4 A (-40..125 C), 5 A at -40..105 C by design (p.5); nominal VIN limited by clamp option.
RON for VIN 2.7..4 V is 36 mOhm typ (25 C) and 58 mOhm max (-40..125 C); ISD for VIN<=5 V is 0.04 uA typ (p.7).
Equation 4 (p.21) is RILM = 2000/(ILIMIT - 0.04), not I = K/R, so limit_constant is -; ICB = 3 A only for RILM short IEC test (p.7).
fast_delay is t_SC = 5 us (p.7), which limits current to ILIMIT rather than opening the FET; t_LIM = 250 us for IOUT > ILIMIT+20%.
overvoltage_rise uses V_OVC (p.7), which clamps output to V_CLAMP rather than opening it; TPS259571 has no OV clamp (p.3, p.18).
V_OVLO (1.13/1.2/1.27 V, p.8) applies only to TPS2595x3.
slope_open uses SR_ON (t_R is 179 us at 5 V, 248 us at 12 V; at 3.3 V SR_ON = 16.3 V/ms, t_R = 157 us, p.8).
No reverse blocking claimed; p.18 block diagram draws a body diode across the FET (pointing IN->OUT).
