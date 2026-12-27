Source is ST DocID2572 Rev 33 (Nov 2013) from RS Online (44 datasheet pages + 1 appended Mouser page = 45 file pages); st.com is blocked.
Standard versions (LD1117S33TR, LD1117S50TR, LD1117DT33TR) have TJ = 0 to +125 C (no ambient range printed); C versions have TJ = -40 to +125 C.
Table 1 lists PTOT = 12 W with no TA/TC or package stated (cannot be 25 C ambient for SOT-223/DPAK at 110/100 C/W), so watts is -.
Table 1 note 1 allows VIN = 18 V abs max when IOUT < 20 mA. Output voltage is ±1% at 25 C, ±2% over full TJ/load range (p1/p12/p13).
Operating input voltage row (p12/p13) gives only max 15 V; line regulation uses Vin 4.75..15 V (3.3 V) and 6.5..15 V (5 V).
IO row (800/950/1300 mA) is the current limit; rated amps is 800 mA (p1). Output capacitor is 10 uF min (p1) and 10 uF in Fig 4 (p8).
SOT-223 pins use 4 for the numbered tab (p29 Fig 14); DPAK uses EP for the unnumbered THERMAL PAD (p6/p32). Both tabs connect to VOUT.
Table 2 gives RthJC = 15 C/W (SOT-223, side tab, left - in theta_jc_bottom) and 8 C/W (DPAK, bottom thermal pad).
DPAK mechanical data uses Type STD-ST (first in Table 19; Fujitsu/IDS subcon variants also listed). Table 20 B inch shows typo 0.64 (mm 6.70).
DPAK footprint (p35/p40) has one combined 6.70x6.70 mm thermal/tab pad (in land_below_*); SOT-223 has no recommended footprint in this PDF.
