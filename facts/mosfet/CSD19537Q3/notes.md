Absolute Maximum Ratings footnote 1 (page 1) notes Typical RthetaJA = 45 C/W on a 1-in^2 2-oz Cu pad for ID = 9.7 A and PD = 2.8 W, while Section 5.2 Thermal Information (page 3) gives Max RthetaJA = 55 C/W for the same board (used in limits.csv). Page 4 also shows Max RthetaJA = 160 C/W on a minimum pad area.
Figure 3-1 (page 1) draws 8 perimeter pins (1-3 S, 4 G, 5-8 D) plus an exposed drain pad below (EP, named D; 9 pads total); on the bottom view (page 8) and PCB pattern (page 9), pins 5-8 merge with the exposed drain pad.
On page 9 (7.2 Recommended PCB Pattern), land_below_across records the 1.900 mm main drain pad depth before the 0.410 mm pin notches; land_below_along is omitted because only the 1.225 mm half-width is printed.
on_ohms_hot is `-` because Section 5.1 has only TA = 25 C values (125 C appears only in Figures 5-7 and 5-8).
CSD19537Q3T.B and CSD19537Q3.B plating variants are omitted from source.csv per rules.
