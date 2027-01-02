Section 5.3 (p.4) lists +/-8000 V contact discharge per ISO 10605 / IEC 62228-3 and SAEJ2962-1, with no IEC 61000-4-2 rating printed, so esd-bus is `-`.
Section 5.2 (p.4) gives HBM ESD +/-4000 V for TXD/RXD/EN and +/-8000 V for LIN/VSUP (lowest taken: 4000 V), whereas p.1 Features states +/-8 kV device HBM certification level.
Page 1 Features lists 4 V to 36 V supply and +/-45 V LIN fault protection, whereas Sections 5.1/5.5 (p.4-5) specify 4 V to 48 V operating VSUP and -60 V to 60 V abs max VLIN.
dominant (LIN VOL, p.6) prints 0.2 x VSUP max for VSUP 7..48 V and 1.2 V max for 4 V <= VSUP < 7 V; the volt-unit row (1.2 V) is recorded.
current_standby (p.5) prints bus dominant (1 mA typ, 2.1 mA max, first printed, taken per rule 6d) and bus recessive (20 uA typ, 35 uA max); current_sleep prints 9/15 uA (4..27 V, first printed) and 30 uA max (27..48 V).
Block diagram (p.19) shows 205 kohm pull-down on EN, contradicting Section 5.6 (p.7) which specifies REN = 125..800 kohm (350 kohm typ).
LIN receiver supports up to 100 kbit/s for in-line programming (p.1, p.19-20), while LIN transmission is up to 20 kbit/s (Table 7-1, p.23). LIN bus passive/fault currents (IBUS_PAS_rec1 20 uA max, IBUS_PAS_dom -1 mA min, IBUS_NO_GND +/-1.5 mA) are HV bus specs, not logic-pin leakage.
