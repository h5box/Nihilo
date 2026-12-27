Datasheet SBOS863D (Rev. D, Nov 2019); Package Option Addendum dated 5-Mar-2026 (pages 31-33), DCK0006A rev D (11/2024), DDF0008A rev E (07/2024).
Only SC70 (DCK) and SOT-23-THIN (DDF) order numbers are listed in source.csv; RSW (UQFN-10) and .A/G4 plating variants are omitted.
Absolute max differential input (VIN+ - VIN-) is -42 V to +42 V; input current into any pin is limited to 5 mA (page 4).
ENABLE pin exists only on DDF and RSW packages, not DCK (SC70-6); section 7.4.5 (page 19) gives 130 us typical settling when enabled.
PSRR (page 5) is printed in uV/V (RTI: -1 uV/V typ, +-5 uV/V max), so `rejection` is left `-` per forms.md.
VOS MAX is printed as +-15 uV (page 5); left without sign in `most` per rule 1.4.
Noise density (page 6) is RTI 75 nV/sqrt(Hz); `noise` holds 75 nV with unit note after `;`.
Front end is capacitively coupled; no series input resistors are tabulated (R_DIFF vs temp is a curve only on page 22, ~4.3 Mohm at 25 C for A2-A5).
Quiescent current `supply_current` uses 25 C typ (48 uA) and -40 C to +125 C max (90 uA) per rule 1.6c; disabled IQ is 10 nA typ / 100 nA max.
ESD CDM is +-1000 V (page 4); RthetaJC(top) is 38.4 C/W (DCK) and 132.7 C/W (DDF); RthetaJC(bot) is N/A.
