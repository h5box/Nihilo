Part ASDMB-25.000MHZ-LC-T decodes (p.6) to 25.000 MHz, temp L (-40C to +85C), stability C (+/-50 ppm STD), blank output load (15 pF), packaging T (1,000 pcs/reel, D=180 mm, p.9-10).
Footer prints Revision: I with "Initial Release 1/8/2025" on every page; no document number is printed.
No full orderable part numbers are tabulated, only the p.6 part-identification key.
Operating Vdd is +1.8 ~ +3.3 V on p.1, whereas p.2-4 electrical tables are headed Vdd=1.8V+/-0.15V, 2.5V+/-0.2V, and 3.3V+/-0.3V.
supply_current and edge use the first matching printed table (p.2, Vdd=1.8V+/-0.15V, 1.0-39.9999 MHz, standard CL=15 pF); at 2.5V/3.3V supply_current (CL=0 pF) is typ 6/7 mA, max 15 mA, and Tr is typ 1.0 ns, max 2.0 ns (p.3-4).
output_high (min 0.8*Vdd) and output_low (max 0.2*Vdd) are identical across p.2-4 for CL=15 pF; CL=25/40 pF options differ at 2.5V/3.3V.
limits.csv: Output has no absolute max voltage or IOH/IOL rating; "Input voltage" (-0.3 to Vdd+0.3 V) is assigned to Standby; junction max 150C is from Absolute Maximum Ratings (p.5).
case.csv: across is the 2.00 mm direction (lead_length 0.65+/-0.10 mm, land_inner 0.70 mm, land_length 0.85 mm) and along is the 2.50 mm direction (pitch 1.65 mm, lead_width 0.65+/-0.05 mm, land_width 0.65 mm); p.7 also notes a 0.25 mm x 45 deg pin-1 chamfer, 0.20 mm land overhang, and a recommended 0.01 uF bypass capacitor between pins 2 and 4.
