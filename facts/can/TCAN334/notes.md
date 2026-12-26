All 16 SOIC (D) orderables are listed (.B/G4 plating variants and SOT-23 DCN numbers omitted); TCAN33xG versions are 5 Mbit/s vs 1 Mbit/s for non-G.
modes holds one word (silent for TCAN330DR/TCAN337DR, standby for TCAN334DR); TCAN330DR and TCAN334DR also have shutdown via pin 5 SHDN, while TCAN337DR has open-drain FAULT on pin 5 instead.
esd-bus is +-12000 V (p. 5 misprints IEC 61400-4-2; p. 1 and p. 21 say IEC-61000-4-2). esd-hbm takes lowest +-4000 V (bus pins are +-25000 V); CDM is +-1500 V.
max for RXD uses Rec Op IOH/IOL 2 mA (p. 5); TCAN337DR FAULT uses ICL min 4 mA at 0.4 V (p. 8); Abs Max IO(LOGIC) is 8 mA (p. 5).
watts is - because p. 6 PD=65 mW is typical operating dissipation at 500 kHz, not a 25 C maximum rating.
dominant_h max is VCC (left -). dominant_difference uses 50-65 ohm row (1.6-3 V); 45-50 ohm is 1.5-3 V (p. 7). current_standby is silent (2.5 mA) or standby (20 uA; <85 C 15 uA); shutdown is 2.5 uA (<85 C 1 uA).
lockout uses falling UV(VCC) (1.65/2/2.5 V); rising is 2.2/2.6 V, hysteresis 200 mV (p. 6). tRXD_DTO is 1.6/3/5 ms (p. 9). bus_leakage <85 C is 6 uA; recessive_difference <85 C is -50..50 mV.
input_current magnitudes: TXD uses IIL (-4..0 uA at 0 V; IIH -2.5..3 uA, ILKG(OFF) -2..2.5 uA); mode pins use IIH (max 10 uA; IIL -4..1 uA, ILKG(OFF) -3..5 uA) (p. 8).
case.csv takes [millimeters] from D0008A (4214825/C, pp. 44-45); controlling dimensions on the drawing are inches.
