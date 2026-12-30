Supply ratings (pp4-5): VDD-VSS is 36 V abs max and 10..33 V recommended; single-supply mode sets VSS=0 V with VDD=10..16.5 V, dual-supply mode is VDD=5..16.5 V and VSS=-16.5..-5 V.
Condition vcc=30V denotes dual supplies VDD=15 V, VSS=-15 V (Tables 5.5-5.6); vcc=12V denotes single supply VDD=12 V, VSS=0 V (Tables 5.7-5.8).
Abs max analog pin low limits are VSS-0.3 V (not GND-referenced) and high limits are VDD+0.3 V; operating ICH (TA=25 C) is +-25 mA vs 30 mA abs max (p4-5).
on_time/off_time are left - because Tables 5.6/5.8 give combined tTRAN (66 ns typ / 117 ns max at +-15 V, -40..125 C, p6; 72 / 128 ns at 12 V, p8) rather than separate tON/tOFF.
off_leakage is IS(OFF) magnitude (p5): -1..0.25 nA at -40..125 C so most is 1 nA; on-leakage ID(ON) is -1.6..0.4 nA over the same range (p5).
supply_current is IDD (p6); ISS is 8 uA typ, 10 uA max (25 C), 12 uA max (-40..125 C).
PW0016A (p28) prints 6.6 / 6.2 TYP for lead span, recorded as 6.2..6.6 mm; land pattern (p29) gives REF values in parentheses (recorded as typical).
Package Option Addendum (p25, 14-Oct-2025) lists only TMUX6136PWR plus .B/G4 plating variants (omitted per forms.md).
SEL1 and SEL2 independently control D1 (S1A/S1B) and D2 (S2A/S2B) with no enable pin; Table 6-1 (p19) connects SxB at SELx=0 and SxA at SELx=1 (chooses: S1B S2B/S1A S2A).
