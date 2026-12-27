Datasheet also lists TJA1027TK/20 in HVSON8 (SOT782-1); omitted per Section 2 because the list only has TJA1027T/20 (SO8/SOT96-1). No packing quantity is printed.
Reflow land pattern (land_*) is absent from TJA1027.pdf and taken from NXP SOT96-1.pdf Fig. 2 (B3, hatched solder lands; dashed 5.50x7.00 mm is occupied area).
No ambient operating range (Tamb) is printed; only virtual junction temperature Tvj -40 C to +150 C (Table 5 p. 10, Table 7-8 headers p. 11/13). No Ptot (watts) is printed.
esd-bus is 8 kV from Table 5 (p. 10, IEC 61000-4-2); Table 9 (p. 15, LIN 2.1 EMC test) reports +/-13 kV (no cap) and +/-12 kV (220 pF) on LIN, >|15| kV on VBAT.
esd-hbm records the lowest pin rating, 2 kV (TXD, RXD, SLP_N); LIN and VBAT are +/-8 kV HBM (Table 5, p. 10).
VLIN absolute rating (-42 V to +42 V) is with respect to both GND and VBAT (Table 5, p. 10). LIN has no continuous IOL/max rating (only IBUS_LIM 40-100 mA).
theta-ja is printed as 145 K/W typical for SO8 in free air (Table 6, p. 10), written as 145C/W.
data_rate is printed as "up to 20 kBd" (p. 1), written as 20 kbit/s.
No TXD dominant time-out timer; only an initial TXD dominant check on entering Normal mode (p. 9, sec. 7.6).
dominant takes first row (vbat=7V, max 1.4 V; second row vbat=18V, max 2.0 V). current_standby/current_sleep take bus-recessive rows (dominant: 100/300/1000 uA, 150/400/1200 uA).
