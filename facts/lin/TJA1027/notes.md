The assigned NXP URL returned HTTP 404; this exact Rev. 3 (18 December 2018) edition was downloaded from static.chipdip.ru (24-page NXP sheet plus a Mouser distributor page 25; page 25 ordering suffixes and HVSON8 TJA1027TK/20 are omitted).
`document` is `TJA1027` from p24 (`Document identifier: TJA1027`); Table 12 (p21) appends the revision as `TJA1027 v.3`.
SOT96-1 (SO8) is drawn on p16 with no land pattern and no cited footprint document (AN10365 covers reflow soldering only), so all `land_*` are `-` per forms.md section 2.
`Rth(j-a)` is printed as `145 K/W` (Typ, Table 6 p10) and recorded as `145C/W`; no `watts` rating or ambient temperature range is printed (only `Tvj` -40 to +150 C).
`VLIN` limiting value (-42 V to +42 V, Table 5 p10) is referenced to both GND and VBAT.
`esd-bus` takes 8 kV from Table 5 (p10, IEC 61000-4-2); Table 9 (p15) also reports LIN EMC test results (+/-13 kV no cap, +/-12 kV with 220 pF).
`dominant` uses the first Table 7 (p12) line (`VBAT = 7.0 V`: max 1.4 V); the `VBAT = 18 V` line gives max 2.0 V.
`current_standby` and `current_sleep` use the bus-recessive lines (Table 7 p11, matching Table 1 p2); bus-dominant values are 100/300/1000 uA (Standby) and 150/400/1200 uA (Sleep).
There is no TXD dominant timeout (`dominant_timeout` is `-`): TJA1027 uses an initial TXD dominant check on entering Normal mode (section 7.6 p9).
