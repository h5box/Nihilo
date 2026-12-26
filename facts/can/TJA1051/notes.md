Table 2 prints TJA1051T/3 without the /1J packing suffix; SO8 variants TJA1051T and TJA1051T/E are included in source.csv (HVSON8 TK/3 omitted).
TJA1051T/E adds an EN pin and Off mode (8 uA max ICC), whereas TJA1051T/3 only has Normal and Silent modes (via pin S).
No ambient temperature range (Tamb) or packing count is printed; characteristics specify Tvj = -40 C to +150 C.
RXD max=2 mA follows forms.md least-of-IOL rule (IOL 2..5..12 mA; IOH magnitude is 1..3..8 mA) on p8.
lockout uses Vuvd(VCC)=3.5..4.5 V; Vuvd(VIO)=1.3..2.0..2.7 V also disengages the transceiver from the bus (p6, p8).
recessive typ is 0.5VCC (formula omitted as -); dominant_difference uses RL=45..65 ohm (45..70 ohm gives 1.5..3.3 V) at VCC=4.75..5.25 V.
input_high/input_low xVCC refers to VIO (2.8..5.5 V); Table 7 footnote 5 notes VIH max is VCC+0.3 V when VCC > VIO.
bus_short strips signs from CANH -100..-70..-40 mA; dominant_timeout footnote 4 notes 0.8 ms min is required for SAE J2284.
ESD HBM is 4 kV on other pins (8 kV on CANH/CANL); IEC 61000-4-2 contact on CANH/CANL is 8 kV.
No PCB land pattern is printed in this datasheet.
