Table 2 (p. 3) omits the /CM,118 suffix and prints TJA1021T/20 (SO8); packing quantity is not stated in TJA1021.pdf.
No ambient temperature range is printed anywhere; limits and tables specify virtual junction Tvj = -40..150 C (Table 7, p. 11).
source.csv differs sets data_rate=10.4kbit/s for TJA1021T/10 and TJA1021AT (fn. 1, p. 3); no spec difference is printed between TJA1021T/20 and TJA1021BT. values.csv data_rate stops at Table 2 fn. [1] (p. 3, up to 20 kBd; p. 1 Sec. 1 mentions networks from 1 to 20 kBd).
Table 5 (p. 10) misprints HBM ESD on WAKE_N, LIN, VBAT, INH as -8 to -8 kV (likely -8 to +8 kV); esd-hbm takes lowest pin value (2 kV, any pin).
esd-bus (LIN): Table 5 prints +-6 kV IEC 61000-4-2 (150 pF, 330 ohm) without explicitly stating contact vs air discharge.
Table 5 lists two absolute-max lines for TXD, RXD, SLP_N (6 V unlimited, 7 V at <500 uA); 6 V taken per rule 6d. Transient Vtrt (ISO 7637) and IWAKE_N (-15 mA) omitted from absolute.
operating VBAT uses Table 7 (5.5..27 V, p. 11); Table 8 dynamic characteristics hold for 5.5..18 V (transmitter may be suppressed above 18 V, fn. 5, p. 15).
max INH uses Table 5 IO(INH) (-50 to +15 mA -> 50 mA magnitude per rule 1.9; Table 7 tests Rsw at -15 mA); TXD is input (its 1.5 mA wake flag IOL is not in max).
values.csv: dominant takes first line (vbat=7V, 1.4 V; vbat=18V gives 2.0 V); current_standby takes recessive (dominant is 300/800/1200 uA); slave_ohms is Rres (Sleep Rpu is 50/160/250 kohm); WAKE_N VIH/VIL are formulas (VBAT-1, VBAT-3.3) so -, and input_current uses ILH (5 uA) while Ipu(L) is -30/-12/-1 uA.
land_* come from NXP SOT96-1.pdf p. 3 Fig. 2 reflow footprint (sot096-1_fr; diagonal hatch = solder lands; dashed 7.00x5.50 mm = occupied area; Fig. 3 wave footprint omitted).
