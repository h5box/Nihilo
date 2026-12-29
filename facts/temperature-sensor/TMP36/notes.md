Downloaded official Analog Devices Rev. H (D00337-0-5/15(H), 19 pp) via LCSC mirror because analog.com frequently disconnects.
Ordering Guide (p19) lists reel quantities as unstated (packing=-) and includes ADW75001Z-0REEL7 (automotive RJ-5, may differ from commercial specs) and TO-92 / die parts, omitted here.
Accuracy (p3 Table 1) gives ±1 °C typ (25 °C) and ±2 °C typ (over rated temp) for both grades; max is ±3/±4 °C for G grade (TMP36GRTZ-REEL7) and ±2/±3 °C for F grade (TMP36FSZ-REEL).
Load Regulation (p3 Table 1) has a misprint on row 2: "−105°C ≤ TA ≤ +125°C" (clearly +105°C..+125°C: 25 typ, 60 max m°C/µA); values.csv uses the wider/25 °C row (−40°C..+105°C: 6 typ, 20 max m°C/µA).
line_regulation (PSRR, p3) uses TA=25 °C row (30 typ, 100 max m°C/V); the 3.0 V ≤ VS ≤ 5.5 V row prints 50 m°C/V typ (no max).
at_zero is 0.5 V from Table 4 "Offset Voltage" (p8); no lookup table exists (table uses t=-). Output Voltage Range (p3) is 100..2000 mV, ISC is 250 µA max, and ISY(OFF) is 0.01 typ / 0.5 max µA.
load_capacitance (p3) prints 1000 pF under Min and 10000 pF under Typ (no Max); guaranteed but not tested (note 2). Startup time (100 kΩ || 100 pF) is also note 2.
time_constant is - because p9 text cites "TMP35 SOIC package ... < 50 sec in air" (< 3 sec in stirred oil bath) rather than TMP36; Figure 18 is a forced-air curve.
Table 3 (p4) gives θJC = 180 °C/W (RJ-5) and 43 °C/W (R-8), omitted from theta_jc_bottom because neither package has an exposed pad. Abs Max operating temp is −55..+150 °C (p4); junction_most uses most=175 C (p4).
Outline (p18) includes a misprint in the SOIC_N note ("ROUNDED-OFF MILLIMETER EQUIVALENTS" for inches in parentheses); no recommended land pattern is drawn for either package.
