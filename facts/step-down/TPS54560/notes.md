Datasheet SLVSBN0C (March 2013 - Revised March 2017); Package Option Addendum dated 10-Nov-2025; DDA0008B drawing 4214849/B 09/2025.
Addendum misprint (p.41): TPS54560DDA prints Op temp `0 to 0` (copied as printed per rule 11); TPS54560DDA.B and TPS54560DDAR both print `-40 to 125`. Plating variants (.B, G4) omitted.
SW absolute max 10-ns transient rating is -2 V to 65 V (p.5). Recommended operating VIN min is VO+VDO on p.5 and 4.5 V in 6.5 (p.6); ambient -40C..125C taken from p.41 Op Temp.
ESD CDM row (p.5) misprints `(HBM)` in parentheses for CDM (`±500 V`).
Duty cycle approaches 100% until BOOT-SW falls below 2.1 V (p.13); Eq 2 uses D(max) >= 0.9. Soft-start time is a formula: tSS(ms) = 1024 / fSW(kHz) (p.15).
Error amp gm is 350 uA/V normal and 78 uA/V during soft-start (p.14). CLK sync range is 160..2300 kHz (p.6).
Overload protection combines cycle-by-cycle peak current limit (7.5 A typ), frequency foldback (div 1/2/4/8), and thermal shutdown (176C trip / 164C release).
EN input current is 4.6 uA typ at threshold +50 mV (on) and 0.58/1.2/1.8 uA at threshold -50 mV (off), with 3.4 uA typ hysteresis current (p.6).
Fig 33 (p.24, VOUT=5V, fSW=400kHz) uses 4x2.2uF (8.8uF) CIN and 3x47uF (141uF) COUT; p.28 requires >= 3 uF effective CIN.
In case.csv (p.49), land_below_across/along are the copper metal pad (2.95 x 4.9 mm), not the solder mask opening (2.71 x 3.4 mm).
