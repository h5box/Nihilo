Source is TI SBOS986E (October 2019, revised January 2022); Package Option Addendum dated 6-Dec-2026, D0008A drawing 02/2019, DBV0005A drawing 08/2024.
Only SOT-23-5 (DBV) and SOIC-8 (D) non-.A orderable numbers are listed in source.csv; TLV9151S (DBV 6-pin), TLV9154 (14-pin), and other dual packages are omitted.
pins.csv uses Table 5-1 (+IN/-IN, p4; Fig 5-1 draws IN+/IN-) and Table 5-3 (+IN A/-IN A/+IN B/-IN B, p6; Fig 5-4 draws IN1+/IN1-/IN2+/IN2-); counts_from uses explicit per-part lines without spaces and prefixes leading '-' with '_' (pin=_-IN, _-INA, _-INB) so facts.py:293 .strip('-') keeps '-' while plain() strips '_'.
pins.csv, limits.csv, and values.csv use the part column for single (TLV9151IDBVR) vs dual (TLV9152IDR) pinouts, amplifier counts, and thermal metrics.
amps is - because Absolute Maximum Ratings (page 9) states only Output short-circuit: Continuous; ISC is +-75 mA typ (page 12; page 22 says +-80 mA).
Input Abs Max (page 9) also lists (V-) - 0.5 V low, differential VS + 0.2 V, and +-10 mA max current; over-supply records (V+) + 0.5 V relative to V+.
junction uses Abs Max 150C max (page 9) because Recommended Operating Conditions specifies only TA (-40C to 125C).
slew is 21 V/us from EC table (page 12; page 1 says 20 V/us); swing_low/swing_high use VS = 16 V rows (VS = 2.7 V rows: 1/6, 5/12, 25/40 mV for no load, 10kohm, 2kohm).
load_capacitance is 1000 pF typ (page 12); Figure 7-3 (page 24) shows G = 1, RISO = 0 ohm overshoot >50% at 340 pF.
shutdown_temperature is 170C from Section 7.3.2 text (page 24; Figure 7-2 draws 150C/140C and 138.7C/W on TLV9151). Page 13 shutdown specs are only for S versions.
