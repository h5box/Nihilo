SLOS081O splits TL082CDR (D/SOIC-8, TL08xC) into "All other devices" (newer die flow: VS 4.5..40V, abs max 42V, GBW 5.25MHz, HBM 1500V revised from 2000V in Rev O) versus legacy NS/PS/TL08xM rows (10..30V, abs max 36V, GBW 3MHz).
Section 5.1 absolute common-mode input limit is (V-)-0.5V to (V+)+0.5V; over-supply records high=+0.5V from VCC+ (low end is -0.5V below VCC-; input current abs max is +-10mA, diode-clamped).
Section 5.1/5.8/5.9 contain TI copy-paste typos naming TL07x ("All TL07xM" on p9, "TL07xC" in p15 footnote 2, and "TL07xC, TL07xAC, TL07xBC, TL07xI" on p16 ZO=125ohm); ZO=125ohm is taken from Table 5.9.
common_low/common_high use Table 5.3 VI ("All other devices": VCC-+4V min, VCC++0.1V max); Table 5.8 VCM at +-15V lists TYP +-11V and MAX -12 to 15V.
swing_low/swing_high subtract VOM (+-13.5V typ / +-12V min at 10kohm, +-10V min at 2kohm) from +-15V.
ISC (+-26mA typ) and CLOAD (300pF typ) appear only in Section 5.7 (TL08xH, p13), not in Section 5.8/5.9 (TL08xC), so short_source, short_sink and load_capacitance are -.
SOIC-8 D0008A drawing (4214825/C, 02/2019) lists inches as controlling with mm in brackets; mm values are copied (land_length 1.55mm, land_width 0.6mm, land_centres 5.4mm, land_pitch 1.27mm).
Section 5.5 prints RthJC(bot) as N/A for D (SOIC) 8-pin, and no power dissipation rating is printed.
Obsolete SOIC-8 orderables (TL082ACD, TL082BCD, TL081ACD, TL081BCD, TL081CD) are included with packing=-; TI plating suffixes (.A, E4, G4) are omitted.
