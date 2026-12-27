Only CLVC2G125IDCURQ1 (VSSOP-8, DCU0008A) is listed; CLVC2G125IDCURQ1.B (.B suffix) and CLVC2G125IDCTRQ1 (SSOP, DCT0008A, thetaJA 220 C/W) are omitted per forms.md s2.
Main datasheet is SCES559C (March 2011); appended addendum is 11-Nov-2025, pack materials 3-Aug-2017, DCT0008A 10/2025, DCU0008A 09/2014, disclaimer 10/2025.
Active-low pins 1OE-bar and 2OE-bar are written 1nOE and 2nOE (bar covers OE only); pin 3 is 2Y and pin 6 is 1Y.
No watts, junction temp, ESD-HBM, theta_jb, theta_jc_bottom, or thermal shutdown is printed (Tstg is -65C to 150C); IIK/IOK clamp current is -50mA (VI/VO<0), IO abs max is +-50mA, VCC/GND +-100mA.
Operating VCC also allows 1.5V min for data retention only; VO operating is 0 to VCC (high/low state) and 0 to 5.5V (3-state); max IO is +-32mA at VCC=4.5V and +-24mA at 3V.
output_high at IOH=-100uA is VCC-0.1V, written -0.1 with ";below vcc"; output_low and output_high hold over -40C to 85C.
Ci prints data inputs 3.5pF and control inputs 4pF (both typ at 3.3V, 25C); took first line (3.5pF) per rule 6d. Co is 6.5pF typ.
Switching table also prints ten (1.2-9.9ns) and tdis (1-11.6ns) across VCC; IOZ is 10uA max at VCC=3.6V; Cpd is 19-22pF enabled, 2-3pF disabled (10MHz, 25C).
VSSOP-8 (DCU0008A): body_across/body_along exclude mold flash (0.15mm/side max, note 3); span prints "3.2 / 3.0 TYP" (took 3.0 least, 3.2 most); land pattern values are reference dimensions in parentheses.
