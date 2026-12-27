SBVS046E (revised April 2026) covers REF3112..REF3140; p24 excludes .B lead-plating variants, leaving 12 orderable numbers (some rows print null (null) for package).
REF3312 in the p5 electrical header is a misprint for REF3112 (not one of the two listed parts).
amps is 25mA from 6.3 Recommended Operating Conditions (p5), though 6.5 Electrical Characteristics specifies regulation over ILOAD = -10mA..10mA (p6).
operating IN min is - because VREF + 0.05 V hangs on VOUT (2.55 V for REF3125, 3.35 V for REF3133); watts is not printed.
drift: typ 5 ppm/C is from the first line (0C..70C, max 15 ppm/C); max 20 ppm/C is from the widest range (-40C..125C, typ 10 ppm/C).
quiescent_current: typ 100 uA at 25C (max 115 uA); max 135 uA over -40C..125C (typ 115 uA) on p7.
short_current gives sourcing 50mA typ (entered) and sinking 40mA typ (p6); load_regulation sinking is 20/50 uV/mA (-10mA < ILOAD < 0mA).
No enable pin (enable_* and shutdown_current are -); no output capacitor is required (output_capacitor is -; 0.47 uF on p18 is input bypass).
