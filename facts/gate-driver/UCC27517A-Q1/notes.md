SLVSC88B (Rev B, August 2015); Package Option Addendum (p25) dated 15-Jul-2026 and DBV0005A drawing 4214839/K (p29-30) dated 08/2024.
UCC27517AQDBVRQ1.A on p25 is excluded as a TI .A lead-finish variant.
Ambient temperature differs: p25 Addendum Op temp and p1 AEC-Q100 Grade 1 state -40C..125C (source.csv), while p5 §8.3 Recommended Operating Conditions and p1 headline state -40C..140C (limits.csv).
OUT pulse rating -2V to VDD+0.3V (<200 ns, p4 §8.1), IOUT_DC 0.3A, IOUT_pulsed 4A (0.5 us), and negative input handling -5V (p1 text; §8.3 lists 0 to 18V) are omitted from limits per forms.md.
control is - (single-channel dual-input: IN+ non-inverting, IN- inverting, unused input acts as enable/disable); inverted is none (p14 Table 4: L,L->L, H,L->H), though driving IN- with IN+=VDD inverts.
supply_current (1mA max) is from p22 §12.4 text ("less than 1 mA"); p5 §8.5 tabulates only IDD(off) startup current at VDD=3.4V (40/100/160 uA for IN+=VDD, IN-=GND).
rise_time is 8ns typ (12ns max) from p6 §8.6 table (p1 Features headline says 9-ns); ROH (p5) is DC P-channel only (p13: effective hybrid pullup ~1.4x ROL).
Input thresholds (VIN_H max 2.4V, VIN_L min 1V, p5) are Schmitt thresholds (p11) independent of VDD; vcc=12V follows the §8.5 header. IN+ has a 230kohm pulldown and IN- a 200kohm pullup (p11).
lockout_rise combines p5 §8.5 TA=-40C..140C min/max (3.70V/4.65V) with TA=25C typ (4.20V); theta_jc_bottom is N/A (no exposed pad).
facts.py:290 uses .strip("-"), turning pin=IN- into IN; input_ohms/input_pull use pin=IN-* (expands strictly to IN- via named()) and input_rise/input_fall use IN-/IN+.
