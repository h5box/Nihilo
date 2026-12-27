Both OPA1678IDR (dual, SOIC-8 D0008A) and OPA1679IDR (quad, SOIC-14 D0014A) share SBOS855E; OPA1677DR (single, SOIC-8, -40 to 125 C) is also listed in source.csv as it uses the same SOIC-8 case.
Package Option Addendum (p.29) and Features (p.1) give Op temp -40 to 85 C for OPA1678IDR/OPA1679IDR, whereas Recommended Operating Conditions (p.6) and EC notes (p.8) list TA -40 to 125 C; source.csv uses p.29 and limits.csv ambient uses p.6.
Supply voltage is specified as 4.5 to 36 V single or +-2.25 to +-18 V dual (p.6), and abs max VS = (V+) - (V-) <= 40 V; written at V+ with V- left -.
Abs max input voltage (p.6) is (V-) - 0.5 V to (V+) + 0.5 V; over-supply records the upper 0.5V above V+. Abs max input current on all non-supply pins is +-10 mA.
Abs max output short-circuit current (p.6) is "Continuous" to VS / 2 (one amplifier per package) with no numeric limit; watts is not printed.
swing_low and swing_high derive from VO MIN (V-) + 0.8 V and MAX (V+) - 0.8 V (p.8), entered as max 0.8 V headroom from each rail (matches p.1 "within 800 mV").
supply_current (IQ per channel, IO = 0 A, p.8) uses TYP 2 mA at 25 C and MAX 2.8 mA at -40 to 125 C (25 C MAX is 2.5 mA).
output_ohms (ZO at 1 MHz) and IOUT refer only to Section 6.8 curves (p.8), so left -.
D0008A (p.50-51) uses inches as controlling dimensions with mm in brackets; mm values are entered here.
