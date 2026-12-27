Thermal resistance contradiction: RθJA is 168.3 C/W in 6.4 Thermal Information (p.5) vs 200 C/W in 6.5 Electrical Characteristics (p.6); used 6.4 per forms.md rule 3.
Ambient temperature contradiction for INA169: p.1 and 6.5 Electrical Characteristics (p.6) specify -40..85 C (and 6.5 also has Operating -55..125 C matching 6.1), while Package Option Addendum (p.21, 10-Nov-2025) lists Op temp -40 to 125 C for both INA139 and INA169.
Storage temperature contradiction: -65..125 C in 6.1 Abs Max (p.4) vs -65..150 C in 6.5 (p.6).
Abs max differential input (VIN+ - VIN-) is -40..2 V and input current into any pin is 10 mA max (p.4); footnote 2 allows pin voltage to exceed abs max if current is limited to 10 mA.
Page 6 merges "Transconductance vs temperature" across two rows: 990/1000/1010 uA/V (VSENSE=10..150 mV) and 10 nA/C (VSENSE=10 mV); gain_drift left `-` because unit is nA/C, not ppm/C.
gain_error left `-`: p.6 has no separate gain error % row (nonlinearity ±0.01% typ, ±0.13% max INA139 / ±0.1% max INA169; total output error ±0.5% typ, ±2% max at VSENSE=100 mV).
noise left `-` (form wants V): p.6 prints output-current noise density 20 pA/sqrt(Hz) and total output-current noise 7 nA RMS (BW=100 kHz).
swing_high is also bounded by common-mode voltage (VCM-0.6 V typ, VCM-1 V max, p.6); section 7.3.1 (p.9) gives VOUTMAX = (V+)-0.7 V-(VIN+-VIN-) or VIN--0.5 V.
Package Option Addendum (p.21) also lists INA139NA/250 and INA169NA/250; .A lead-finish variants are excluded per forms.md rule 2.
