Source: Microchip DS20002090F (Rev F, Feb 2022) from electrokit.com (microchip.com refuses programs); p33 prints 6 full QFN-20 orderable examples.
MCP73871-2CCI/ML is not printed in full in p33 examples (only MCP73871T-2CCI/ML), but is defined by the p33 key (blank=tube/tray, 2CC=4.20V/6h/3.1V LBO); no packing quantities are given.
differs omits LBO threshold (no charger item): 1AA/1CA/2AA/3CA disable LBO while 2CC/4CC set 3.1V; timer=disabled matches p33 (p8 prints 0 Hours).
limits.csv: operating IN low is VREG+0.3V on p4 (4.5V for 2CC) while p8 AC header says 4.6V..6V; over-supply counts from VDD=VIN or VBAT (counts_from set to IN); max uses 4mA VOL test current (ISINK is 16mA typ/35mA max, no min).
charge_current: p5 also lists USB rows PROG2=Low 80/90/100mA and PROG2=High 400/450/500mA (SEL=Low, no rset); end_current takes first PROG3=10kohm row (PROG3=100kohm is 7.5/10/12.5mA, mislabeled "Ratio" despite mA units).
again_threshold is printed as VREG - 0.21V / -0.15V / -0.09V (entered as -0.21..-0.09); lockout_rise/fall are formulas of VREG (+0.05/+0.15/+0.25V and -0.07/+0.07/+0.17V, p4).
pass_ohms is 200mohm typ at VDD=4.5V TJ=105C for all three FETs (IN-to-OUT p5, Charge & BAT-to-OUT p6); standby_current uses Charge Complete 260/350uA (Standby row is 180/300uA, Shutdown 28/50uA).
Contradictions: p18 §4.1 says UVLO reverse discharge <2uA vs p6 table 30uA typ/40uA max; p16 §3.14 says TE low enables timer then later says low stops timer (p22 §5.2.5 agrees low enables).
input_capacitor: p14 §3.1 states 4.7uF min while p2/p23 schematics show 10uF; output_capacitor is 4.7uF min on both OUT and VBAT (p14-15, p24).
case.csv: on p29 land pattern X1, Y1, X2, Y2 are in the MAX column (most); C1/C2 in NOM (typical); G1 is pad-to-EP (0.20mm min).
