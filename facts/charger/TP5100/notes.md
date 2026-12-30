Edition prints no document number, revision, or date (URL dated 20260625).
source.csv: TP5100 is Device Marking and TP5100-QFN16 is Orders Model (p.4); packing reel 5000 is on p.16 (13Inch, 5000 pcs/disc).
limits.csv amps: Table 1 (p.6) stops at Rs=67mOhm (1500mA typ), while title (p.1), text (p.2/10), and Table 2 (p.12) go up to 2A/2000mA at Rs=0.05Ohm.
limits.csv operating: Table 1 (p.6) gives VIN 4.5V..12V, while text on p.2 and p.8 states 5V to 12V.
values.csv charge_voltage / slow_threshold: 8.4V (2S) mode values used per Table 1 header ("otherwise refers only 8.4V"); 4.2V (1S) mode in Table 1 has VFLOAL 4.158/4.2/4.242V (listed above 8.4V) and VTRIKL 2.8/2.9/3.0V.
values.csv slow_current: taken from Table 1 (p.6) ITRIKL (240/300/360 mA at RS=0.1Ohm); Table 3 (p.12) also gives RTRICK=0 -> 30%, 160K -> 50%, NC -> 100% of IBAT.
values.csv regulation_temperature: Table 1 TLIM and p.14 thermal limiting give 110C, contradicting p.10 text (145C) and below AMR max junction 120C (p.3).
values.csv again_threshold: Table 1 gives VFLOAT-VRECHRG 80/150/200 mV, contradicting p.10 (8.1V/4.05V) and p.14 (90%); p.13 says 8.25V/4.05V (150mV below).
values.csv supply_current / lockout_hysteresis: Table 1 ICC has no charging-mode line (only 150/200 uA no-battery and duplicated 120/180 uA standby/shutdown lines); VUVHYS misprints its parameter name as "lockout threshold".
case.csv height: p.16 prints A as 0.700/0.800 min and 0.800/0.900 max without specifying which package option applies; CS has internal 200k/200k divider to VREG/GND (p.5/11); no land pattern is given.
