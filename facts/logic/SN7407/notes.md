Datasheet SDLS032H (revised Sept 2016) covers SN5407/SN5417/SN7407/SN7417; Package Option Addendum is dated 22-Dec-2026.
source.csv lists all SOIC-14 (D) full numbers: SN7407DR (active, reel 2500), SN7407D (obsolete, packing `-`), and 15V variants SN7417D/SN7417DR (differs=absolute=15V; .A/E4/G4 plating variants omitted).
limits.csv max is 40 mA per Section 6.3 (IOL for SN7407/SN7417); note Section 9.1 and 9.2.2 text erroneously mention 30 mA (the SN5407/SN5417 value).
limits.csv esd-hbm is 2000 V (CDM is +-1000 V, Section 6.2). No Ptot (watts) rating is printed (p1 mentions 145 mW typical power dissipation).
delay takes first-printed tPLH (6 typ / 10 max ns) per forms.md §1.6.d from the first load (RL=110 ohm, CL=15 pF, VCC=5 V, TA=25C); slower tPHL is 20 typ / 30 max ns. Second load (RL=150 ohm, CL=50 pF): tPLH 15 ns max, tPHL 26 ns max.
supply_current takes ICCH (29 typ / 41 max mA at VCC=MAX=5.25 V, typ at 5 V/25C); ICCL is 21 typ / 30 max mA.
output_high is `-` (open-collector output; IOH leakage is 0.25 mA max at VOH=30 V, VCC=4.75 V). output_low excludes the IOL=30 mA row (SN5407/SN5417 only).
input_current takes |IIL|=1.6 mA max (-1.6 mA printed at VIL=0.4 V); II is 1 mA max (VI=5.5 V), IIH is 40 uA max (VIH=2.4 V). above_supply=yes because abs max VI=5.5 V is fixed against GND (not tied to VCC).
input_ohms and input_pull are `-` (Fig 3 shows nominal 6 k ohm input resistor behind TTL emitter, not a plain pull-up; Section 11.1 warns inputs must never float).
theta_jc_bottom is `-` (Section 6.4 lists only RthetaJC(top)=47.1 C/W for D/SOIC-14; no exposed pad). Page 2 rev history has typo "SN7404" for SN7407.
