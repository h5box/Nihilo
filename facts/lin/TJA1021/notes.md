nxp.com returned HTTP 404 for both TJA1021.pdf and SOT96-1.pdf; exact Rev. 9 (10 February 2023) PDF obtained from static.chipdip.ru (p. 26 is a Mouser wrapper page; excluded from order numbers).
source.csv: Table 2 (p. 3) omits /CM,118 (seen only on Mouser p. 26) and gives no ambient range or packing; TJA1021AT/TJA1021BT have no stated electrical differences from /10 and /20.
limits.csv: TXD/RXD/SLP_N absolute max uses the unconditional 6 V line (7 V allowed only for I < 500 uA). INH max is 50 mA from Table 5 IO(INH) (-50 to +15 mA).
limits.csv: Table 5 HBM ESD for WAKE_N/LIN/VBAT/INH prints -8 in both Min and Max columns (misprint for -8/+8 kV); esd-hbm uses the lowest pin rating (2 kV).
limits.csv: operating VBAT uses Table 7's 5.5 to 27 V (Table 8 dynamic characteristics cover 5.5 to 18 V; transmitter may be suppressed above 18 V per note [5]). Only Tvj (-40 to +150 C) is given, no Tamb range.
values.csv: data_rate most is 20 kbit/s from Table 2 note [1] (p. 1 states 1-20 kBd). dominant takes first printed line (1.4 V max at vbat=7.0V; 2.0 V max at 18 V). current_standby takes first printed line (bus recessive; dominant is 300/800/1200 uA).
values.csv: input_current for WAKE_N takes Ipu(L) (1/12/30 uA, p. 12), both first printed and highest magnitude; ILH (p. 13) is -5/0/+5 uA. TXD IOL (1.5 mA) is a Standby wake-up output current, excluded.
values.csv: WAKE_N VIH/VIL are formulas of VBAT, so -. Rth(j-c) = 15 K/W (p. 11) is HVSON8 only, so theta_jc_bottom is -.
case.csv: TJA1021.pdf draws only the SOT96-1 (SO8) outline (p. 18), with no recommended land pattern and no reference to a footprint file; NXP SOT96-1.pdf returned 404 and no distributor mirror was found, so all land_* are -.
