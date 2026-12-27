Cover SLVS577E revised DECEMBER 2014; Package Option Addendum 7-Oct-2025 (p23-24), Pack Materials 23-Oct-2025 (p25-26), DRC0010J drawing 4218878/B 07/2018 (p28-30). DSC0010J (p31-34, 4221826/E 03/2026) and TPS61202DSCR/DSCT are WSON-10 (0.8 mm max) and omitted.
DRC variants ending in .B or G4 are omitted per forms.md; note TPS61200DRCRG4 shows Op temp -40 to 85 C on p23, while all other DRC rows show -40 to 125 C.
Temperature mismatch: Recommended Operating Conditions (p5) give TA -40..85 C and TJ -40..125 C, whereas Package Option Addendum (p23) lists Op temp -40 to 125 C (source.csv uses p23, limits.csv uses p5).
amps is - (no output current in Recommended Operating Conditions; p1 headline cites 300 mA at 3.3 V, VIN>=2.4 V and 600 mA at 5 V, VIN>=3 V). watts is - (p21 gives 971 mW at TA=85 C, not 25 C).
switch_limit (I_LIM 1200/1350/1500 mA) is an average inductor current limit, not peak or valley (limit_kind=-). Soft-start has no fixed timer (ramps limit from 400 mA with VOUT, p12).
VAUX (power-out, 2.4-5.5 V) adds 4 uA typ / 6 uA max IQ and 1 uA typ / 2 uA max ISD beyond the VIN and VOUT rows on p6; ILKG(L) is 0.01/1 uA, ILKG(UVLO) 0.3 uA max.
EN uses rule 6d (VIN<0.8 V: 0.1/0.9 x VIN); p6 also gives 0.2/0.8 x VIN for 0.8<=VIN<=1.5 V and 0.4/1.2 V for VIN>1.5 V. UVLO thresholds are at the external UVLO comparator pin (tie to VAUX if unused).
input_capacitor combines p16 (>=4.7 uF) and p14 Table 2 (10 uF). output_capacitor is 2x10 uF (20 uF) from p14 Table 2, whereas p1 Typical Application shows 10 uF; VAUX needs >=0.1 uF (1 uF for VOUT<2.5 V, p16).
DRC0010J land pattern (p29) prints reference (mm) dimensions only, omits land_outer/land_inner, and adds tie-bar stubs giving (3.4) mm overall beyond the (2.4) mm thermal pad body (EP connects to PGND).
PS=High disables Power Save, PS=Low enables it (always enabled in Down Conversion mode, p13). Fixed versions (TPS61201/TPS61202) require FB tied directly to VOUT.
