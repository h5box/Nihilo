Shared datasheet SBOS857E covers TMP235 (10 mV/C, -40C..150C, 2.3V..5.5V) and TMP236 (19.5 mV/C, -10C..125C, 3.1V..5.5V).
`ambient` in limits.csv uses Section 6.3 Recommended Operating Conditions (-40C..150C); TMP236 operating/measurement range in Section 6.5 and Package Option Addendum is -10C..125C (`measures`).
Section 6.4 Thermal Information heading prints only `TMP235` (DBZ RthetaJA=167C/W, RthetaJB=146C/W, RthetaJC(top)=90C/W, psiJT=35C/W, psiJB=146C/W); no RthetaJC(bot) is listed.
Page 1 Features prints `±2.5°C (maximum): -10°C to +125°C (TMP236)` and `9 µA (typical)`, contradicting Section 6.5 (TMP236A2 ±2°C max, TMP236A4 ±4°C max, TMP236 IDD 10 µA typ at 25C/3.1V).
`table` uses the Piecewise Linear Values column from Table 4 (p. 10), which Section 7.3 states defines device accuracy; Ideal Linear value at 125C is 2838 mV vs 2842.4 mV piecewise.
Table 2 (p. 9) lists the first slope segment as `-40 to +100` °C (19.5 mV/C) even though TMP236 Table 4 only spans -10C to +125C.
Section 6.5 `ZOUT` also lists 50 ohm typ at f=500Hz (IOUT=100uA); `tRES` (1.3s) is specified only for SC70 (30C air to +125C fluid bath), no DBZ/SOT-23 value is given.
Section 6.1 also lists output current -30..+30 mA, latch-up current -200..+200 mA, Tstg -65..+150C, and VDD has no MIN printed; CDM ESD is ±1000V.
Package Option Addendum (p. 14, dated 29-Nov-2026) marks TMP235A4DBZT, TMP236A2DBZT, and TMP236A4DBZT as Obsolete (Call TI); `.A` and `G4` plating variants and DCK (SC70) parts are omitted per forms.md.
