DRV8871DDA is marked Obsolete in the addendum (p. 18); .A, .B, and G4 plating variants are omitted.
amps uses Abs Max 100% duty cycle 3.5 A (p. 3) because Rec Op only lists Ipeak 3.6 A (p. 4); p. 12 text notes 2 A RMS on standard FR-4 at 25 C.
pwm_most takes Rec Op 200 kHz max (p. 4, >=800 ns pulse, 16%-84% duty cycle at 200 kHz); section 7.1 text (p. 7) says 0 to 100 kHz.
both_ohms is left - because p. 5 lists HS (307/360 mohm) and LS (258/320 mohm) separately; p. 1/7 text quotes 565 mohm typical combined.
input_current is IIH at VIN=3.3 V (33 typ, 100 max uA, via 100 kohm pulldown); IIL at VIN=0 V is -1 to 1 uA (p. 5).
ILIM is absent from Abs Max (p. 3) and Rec Op (p. 4); min allowed RILIM is 15 kohm (p. 9). CDM ESD is +-750 V (p. 3).
Other p. 5 timings: VHYS=0.5 V typ, tPD=0.7/1 us, tsleep=1/1.5 ms, tBLANK=2 us. No 25 C watts rating is given; p. 16 example uses RthetaJA=48 C/W vs 41.1 C/W in table 6.4.
case.csv uses the first-printed DDA (R-PDSO-G8) drawings (pp. 21-23; thermal land pad 2.95x4.90 mm copper, 2.40x3.10 mm solder mask opening).
PDF also appends newer DDA0008B (4214849/B, 09/2025, pp. 24-26): exposed pad 2.11-2.71x2.8-3.4 mm, land centres 5.4, length 1.55, width 0.6, thermal copper 2.95x4.9 mm (mask 2.71x3.4 mm).
