Primary doc ETR0341-015 (Farnell, no date) links externally to torexsemi.com (blocked) for SOT-25 package/thermal PDFs; doc b is ETR0341-008 (DigiKey, no date) for B24 outline and B26 thermal data.
XC6220B331MR-G comes from the ordering key (p2): B=no CE pull-down, with CL auto-discharge; 331=3.30 V; MR-G=SOT-25, RoHS halogen-free, 3000/reel.
SOT-25 Pd (p4): 250 mW bare (recorded), 600 mW (40x40 mm board), 760 mW (JESD51-7). theta-ja 166.67 C/W and Tj max 125 C are from B26 (40x40 mm board; no Tj max in p4 AMR).
output_voltage/tolerance: HS mode (30 mA) is 3.2670..3.3330 V (x0.99..x1.01, p1 prints +/-1%); PS mode (0.1 mA) is 3.2340..3.3660 V (x0.98..x1.02, +/-2%).
dropout p1 headline 20 mV@100 mA is for VOUT=3.0 V; Voltage Chart 2 (3.30 V, p8) gives 60/95 mV at 300 mA and 655 mV max at 1000 mA.
ISTBY (p5) printed -0.1..0.1 uA (typ 0.01 uA) and ICEH (p6, A/B) -0.1..0.1 uA; written unsigned per rule 9. CE open is undefined on B series (p3).
CIN/CL: p11 table (3.00..3.50 V) recommends CL=4.7 uF with CIN=10/22 uF (recorded) or CL=47 uF with CIN=4.7 uF; p1 generic circuit draws CIN=CL=10 uF. No max CL stated.
reverse=diode: p2 block diagram shows parasitic diode across P-ch MOSFET (VOUT to VIN); p4 limits VOUT to VIN+0.3 V.
case.csv: body thickness 1.1+/-0.1 mm (seated height 1.3 mm max, B24). SOT-25 land pattern missing from both PDFs. ETR0341-008 p4 lists IOUT max 1400 mA (dropped in -015). No ESD HBM rating.
