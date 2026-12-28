Source PDF is TI TS3USB221A SCDS277C (rev C, revised October 2024; 27 pages incl. Addendum dated 8-Nov-2025, tape/reel info 3-Sep-2026, RSE0010A drawing 4220307/A 03/2020).
source.csv lists only TS3USB221ARSER (UQFN-10 / RSE, reel 3000), omitting TI plating variants (.A, .B, G4).
limits.csv esd-hbm is 7000V (all pins except I/O to GND; I/O to GND is 12000V HBM; CDM is 1000V, p. 4). max, watts, and junction are - (not printed; Tstg is -65..150C).
limits.csv operating for S nOE has high=- (given as VCC in VIH); VI/O is 0..5.5V (5.5 V tolerant, but p. 4 note 1 warns RON rises up to 100 ohm for VI/O > 3.6V).
values.csv signal_high is - because VI/O max (5.5V) is referenced to GND rather than VCC (2.3..3.6V). on_ohms uses first row (VI=0V IO=30mA: 3 typ / 6 max); VI=2.4V IO=-15mA is 3.4 typ / 6 max (p. 5).
values.csv off_leakage is IOZ (1uA max, p. 5); I(OFF) at VCC=0V is 2uA max (0..5.25V/3.6V) and 1uA max (0..2.7V). Low-power ICC (nOE high) is 1uA max; dICC (VCC=3.6V, input 1.8V) is 20uA max.
values.csv on_time/off_time use S to D, nD at VCC=3.3V±10% (p. 6); nOE to D, nD is 17ns/10ns max. dRON match is 0.2 ohm typ; tSK(O)/tSK(P) are 0.1 typ / 0.2ns max.
case.csv RSE0010A (p. 24): 4-sided no-lead UQFN-10, body_across/span 1.45..1.55 mm (between 4-pin rows), body_along/span_along 1.95..2.05 mm (along 4-pin rows, pitch 0.5 mm); standoff 0.00..0.05 mm; pads vary (8 side 0.3..0.4, 2 end 0.35..0.45 long; 4 inner 0.15..0.25, 4 corner 0.2..0.3, 2 end 0.25..0.35 wide).
lands.csv added for UQFN-10 (p. 25, top view, center origin) because pads have 3 distinct sizes/orientations; case.csv land_* are -. Solder mask NSMD 0.07 MAX, R0.05. Table 4-1 (p. 3) lists pin 8 (D+) before pin 7 (D-).
