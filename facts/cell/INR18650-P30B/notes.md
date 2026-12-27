Source is Molicel's official v1.0 PDF from molicel.com (URL suffix 80111-2; no document number or date printed; PDF metadata date 2023-01-31).
A newer v1.1 revision hosted on epectec.com (metadata date 2023-08-17) raises Discharge Current from 30 A Continuous to 36 A Maximum (80C cut-off) and Charge Current 9 A cut-off from 60C to 70C; v1.0 is used here per README maker-site preference.
Both charge_current max (9 A, 60C cut-off) and continuous discharge amps (30 A, 80C cut-off) are temperature cut-off-limited; no pulse current (peak-amps) rating is printed.
capacity table lists 2900 mAh min / 3000 mAh typ (10.4 / 10.8 Wh) without specifying the test rate (rate=-).
ac_ohms (8 mOhm typ at 30% SOC) does not explicitly state 1 kHz; dc_ohms is 17 mOhm typ at 50% SOC.
discharge_curve was read from the 0.2C curve (at 23C, CC to 2.5 V) scaled to the curve's actual 2923 mAh endpoint (starts at 4.20 V, dropping to ~4.16 V right after start).
cycles is - (no EOL rating stated); Cycle Characteristics graph (23C) shows 500 cycles ending near 86% (+1C/-1C, +3C/-1C) and 70% (+1C/-100W).
Bare unprotected flat-top cylindrical 18650 cell (steel can, 47 g max; Diameter 18.6 mm max, Height/length 65.2 mm max).
