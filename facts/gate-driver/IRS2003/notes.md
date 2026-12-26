Official International Rectifier PD60269 (2006-11-27, prior to Infineon acquisition); p14 lists IRS2003STRPbF as 8-Lead SOIC Tape & Reel without printing reel quantity (packing left -).
Pin 3 (LIN) is active-low (overbar stripped in pins.csv) with an internal pull-up to VCC, while pin 2 (HIN) has an internal pull-down (p4 block diagram, which misprints HIN as "IHN").
HO abs max (p2) is VS-0.3 to VB+0.3 V (only the lower VS-referenced offset fits one counts_from row); allowable dVS/dt is 50 V/ns.
p3 specifies IIN+ = 3 uA typ / 10 uA max (HIN=5 V, LIN=0 V) and IIN- = 5 uA max (HIN=0 V, LIN=5 V); only VCC UVLO is specified (no high-side VBS UVLO).
p1 prints 130 mA / 270 mA (minima); p3 lists typicals 290 mA source / 600 mA sink (PW <= 10 us).
p2 gives max TJ = 150 C with no min TJ, and no ESD rating is printed in PD60269; p12 includes an 8-lead SOIC footprint with outer 6.46 mm and pad 1.78 x 0.72 mm.
