SCHS122O (Nov 1997, rev Jan 2026) covers HC/HCT 4051/4052/4053; only CD74HC4051 SOIC (D) 16-pin orders are listed (M96.A, M96G4 omitted per TI rule).
p6 Abs Max VEE prints MIN 0.5, MAX -7 V and p7 Rec Op VEE prints MIN 0, MAX -6 V (columns swapped); entered as -7V..0.5V and -6V..0V.
p6 Abs Max VSEL/VEN (ENbar, Ax, SELx) prints -0.5 to 30 V, conflicting with the VCC+0.5V / VEE-0.5V diode current conditions above; copied as printed.
p7 Table 5.3 Thermal Information for CD74HC4051 omits D (SOIC) and lists only N (PDIP), NS (SO: RthetaJA 99.3 C/W), and PW (TSSOP), so thermal items are `-`.
p9 rON also prints VEE=-4.5V, VCC=4.5V (45 typ, 195 max over -55..125C); rule 1.6d selects the first vcc=4.5V row (VEE=0V, 90/270 ohm).
p9 delta-rON (8.5 ohm typ at 0/6V) is channel-to-channel matching, not signal-voltage flatness, so on_ohms_flat is `-`.
p10 IIZ (4051) and ICC also print -5/5V (±4 uA, 320 uA max); p14/p16 tPHZ/tPLZ and tPZL/tPZH also print -4.5/4.5V (55/48 ns max); 0/6V rows entered.
p17 labels CI (5 pF typ) "Switch input capacitance" and CCOM (25 pF typ) "Common output capacitance" without ON/OFF state, so both are `-`.
p1 features lists -40 to +125C and 4.5-5.5V (HCT values), while p7 Rec Op lists -55 to 125C and 2-6V for HC.
p44 D (R-PDSO-G16) drawing (4040047-6/M 06/11) gives inches (mm) with no land pattern; mm values taken.
