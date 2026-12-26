Only SO8 (SOT96-1) variants TJA1044BT and TJA1044CT are added to source.csv; HVSON8 K variants are omitted.
TJA1044GT/3 has VIO on pin 5; TJA1044GT and TJA1044T have pin 5 NC and tie internal I/O supply to VCC.
No ambient temperature range (Tamb) or packing count is printed; characteristics specify Tvj = -40 C to +150 C.
RXD max=1 mA reflects both IOH min magnitude (1..9 mA) and IOL min (1..12 mA) on p11.
Table 5 limits TXD, RXD, STB to -0.3 V..VIO+0.3 V (VCC+0.3 V on non-VIO) and never above 7 V.
lockout uses Vuvd(swoff)(VIO) on GT/3 and Vuvd(swoff)(VCC) on GT/T (bus release); Vuvd(stb)(VCC)=3.5..4.3 V only enters Standby.
recessive typ is 0.5VCC (formula omitted as -); dominant_difference uses RL=50..65 ohm (45..70 ohm gives 1.4..3.3 V).
input_high/input_low xVCC on GT/3 refers to VIO (2.91..5.5 V); loop_delay uses TXDL-RXDL (TXDH-RXDH is identical).
ESD HBM is 4 kV any pin (8 kV on CANH/CANL); IEC 61000-4-2 contact on CANH/CANL is 8 kV.
No PCB land pattern is printed in this datasheet; Rth(j-c) on p10 is for HVSON8 only, not SO8.
