TI SBOS561C (March 2012, Revised May 2024; addendum 5-Dec-2026); TLV3201AIDBVR (SOT-23-5/DBV, single) and TLV3202AIDGKR (VSSOP-8/DGK, dual) share this form.
Extra source.csv rows list TLV3201AIDBVT (DBV) and TLV3202AIDGK (DGK); .B plating variants and DCK/SOIC packages are omitted.
amps is 100mA from AMR "Output short circuit(3): Short-circuit to ground" (p4); no separate continuous output current rating is printed.
ambient uses Recommended Operating -40C..125C (p4); AMR Operating is -55C..125C (p4); junction uses AMR max 150C (no min).
AMR input pins are diode-clamped and must be current-limited <= 10 mA if swinging > 0.5 V past rails (p4); esd-hbm is 2000 V (CDM: ±2000 V TLV3201, ±1000 V TLV3202).
Electrical values use VCC = 5V tables (Sections 6.5-6.6, p5) as first printed; VCC = 2.7V tables (6.7-6.8, p6) also exist.
Sec 6.6 header says over temp yet lists max 50 ns on both 20mV/100mV rows plus a group-level TA = -40..125C max 55 ns row (no overdrive); both overdrives take most=55 ns per rule 6c. output_low/output_high/supply_current pair 25C typ with -40..125C max.
bias_current is 25C (max 5 nA over -40..125C); supply_current_of is one ("40µA per Channel" on p1); offset differs (TLV3201 max 3/4 mV, TLV3202 max 5/6 mV).
theta_jc_bottom is - (no exposed pad; Sec 6.4 only gives RθJC(top): 108.7 C/W DBV, 92.5 C/W DGK); p22 Rev. C note misprints DGK Tja as 143.6 (p4 table has D=143.6, DGK=201.9).
counts_from uses IN-/IN+ (1IN-/1IN+, 2IN-/2IN+) because facts.py:290 strip('-') breaks trailing - pins; land_outer/land_inner are - (not printed on p35/p38).
