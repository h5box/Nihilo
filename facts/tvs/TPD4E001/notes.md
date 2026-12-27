TI datasheet SLLS682P (July 2006 - Revised January 2025), 32 pages including addendum dated 5-Mar-2026 (p.14) and DBV0006A drawing 4214840/G 08/2024 (p.24-25).
source.csv lists DBV variants only: TPD4E001DBVR and alternate-pinout TPD4E001RDBVR (p.3 Fig.4-5: pin2=VCC, pin5=GND, pin4=IO4, pin6=IO3). .B variants and DCK/DPK/DRL/DRS packages are omitted.
pins.csv: VCC is marked `passive` per the `tvs` family rule (p.9 states it is a passive device and may float with a 0.1 uF cap, though p.3 calls it Power-supply input).
esd-hbm: p.4 sec.5.2 (DBV/DCK) gives +/-2000 V on all pins except 1, 3, 4, 6 (i.e. GND and VCC) and +/-15000 V on pins 1, 3, 4, 6 (IO1-IO4); recorded lowest value 2000V.
peak-amps: p.4 sec.5.1 abs max I(Surge)=5.5A (8/20us); p.5 sec.5.6 tests VC=17V TYP at IPP=5A (8/20us).
clamp: positive transients for HBM (10A), IEC contact (24A), and IEC air-gap (45A) are formulas VCC+25V, VCC+60V, VCC+100V (recorded negative numeric MAX rows -25V, -60V, -100V per forms.md rule 1.5).
p.4 sec.5.4 prints "IO1, IO2 pins" (likely a typo for IO1-IO4). p.5 sec.5.6 has typo "ICE61000-4-5" in footnote (2).
reverse: Vi/o=GND to VCC with header VCC=5V+/-10%; max leakage +/-1nA recorded as 1nA (unsigned) over vr=0V..5.5V. capacitance_curve is `-` since table gives C_I/O=1.5pF TYP at VCC/2=2.5V.
