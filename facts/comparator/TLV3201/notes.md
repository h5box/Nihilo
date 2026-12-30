SBOS561C (revised MAY 2024) includes Package Option Addendum dated 5-Dec-2026 (p23-24) and drawings DBV0005A (08/2024, p34-35) and DGK0008A (04/2023, p37-38).
.B plating variants, SC70 (DCK), and SOIC (D) packages are omitted per forms.md; TLV3201AIDBVT (reel 250) and TLV3202AIDGK (tube 80) share the listed packages and are included.
Electrical/switching values use 6.5 and 6.6 (VCC=5V, p5, first printed) rather than 6.7 and 6.8 (VCC=2.7V, p6).
In 6.6 (VCC=5V, p5, CL=15pF), delay_falling is High to low (45 ns typ @20mV, 42 ns typ @100mV) and delay_rising is Low to high (47 ns typ @20mV, 43 ns typ @100mV). Each block prints MAX 50 ns at 25C and a shared TA=-40C to 125C row with MAX 55 ns, taken as most=55 ns for both overdrives per rule 6c.
6.1 lists Output short circuit MAX 100 mA (used for amps) and Signal input pins -0.5V to (VCC)+0.5V (current clamped +-10 mA max); OUT/1OUT/2OUT have no absolute max voltage row.
6.4 prints RthetaJC(top) only (no RthetaJC(bot) or exposed pad), so theta_jc_bottom is -. IQ is 40 uA typ / 65 uA max (per channel per p1 Features, so supply_current_of=one).
VIO, RthetaJA, RthetaJB, and comparators differ between TLV3201AIDBVR (single, SOT-23-5) and TLV3202AIDGKR (dual, VSSOP-8). CDM ESD is +-2000V (TLV3201) / +-1000V (TLV3202); HBM is +-2000V.
6.1 absolute max operating temperature is -55C to 125C, while 6.3 recommended specified temperature is -40C to 125C (ambient).
Note on tooling: facts.py line 295 calls `.strip("-")` on `counts_from` `pin=`, so `pin=IN-/IN+` and `pin=1IN-/2IN-/1IN+/2IN+` are grouped ending in `+` to preserve exact `IN-`/`1IN-`/`2IN-` names.
