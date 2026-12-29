No date is printed on the datasheet (Rev 1.9); PDF metadata CreationDate is 2025-11-28.
The Rev 1.9 title states 100V (Abs Max Vin=-0.3V to 100V), while operating Vin is 5V to 80V (older Rev 1.0 title stated 80V).
Power dissipation is listed as "Internally limited"; ambient temperature range is not specified (only TJ operating -40 to 125 C and TJ max -40 to 150 C).
ESD (HBM) is printed as ">3000 V". Thermal shutdown is stated as built in, with no threshold temperature given.
The internal switch is a BJT (VCE saturation 0.87 V typ at VFB=0V, Iout=0.4A), so high_ohms is left as -; block diagram Figure 3 shows 150 mV / 150 mohm current-sense components, whereas Table on p.5 specifies Switch Current Limit IL = 0.5 A typ.
Output short protection reduces switching frequency from 150 kHz to 45 kHz (recorded as overload=foldback).
EN is active-low (floating defaults low = ON); only Typ thresholds are given (1.6 V High/OFF = enable_rise, 0.8 V Low/ON = enable_fall). EN leakage current IH (OFF, VEN=2.5V) is 6 uA typ / 20 uA max; IL (ON, VEN=0.5V) is recorded in enable_current.
Page 9 gives the SOP8-EP mechanical outline (including exposed bottom pad D1/E2) with pitch e as 1.140 to 1.400 mm min/max, and no recommended PCB land pattern or stencil drawing.
