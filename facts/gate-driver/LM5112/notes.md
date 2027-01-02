Datasheet SNVS234C omits the HVSSOP (DGN) 8-pin mechanical drawing; TI's LM5112MYX/NOPB product page identifies package variant dgn0008a, so TI's standalone drawing DGN0008A (4218836/A, https://www.ti.com/lit/pdf/pptd274) is used as document B for case.csv.
On DGN0008A board layout (p.B2), the solder-mask-defined thermal pad copper is 2 x 3 mm (recorded for land_below_across/land_below_along), with a 1.88 x 2 mm solder mask opening.
Both VEE (power ground; EP is bonded to die substrate and connected to VEE) and IN_REF (input signal ground) are marked ground; Section 6.1 (p.4) gives IN_REF to VEE abs max -0.3 V to 5 V for split-supply operation, and does not list an abs max rating for OUT.
LM5112 is a single-channel low-side driver offering both non-inverting (IN) and inverting (INB) inputs (Table 1, p.10), so control and inverted are `-`.
Section 6.5 (p.5) prints both input levels (VIH/VIL) and Schmitt thresholds (VthH/VthL) under VCC = 12 V (table header), so both pairs are recorded.
lockout_fall (2.8 V) comes from Section 7.3 text (p.9), since Section 6.5 (p.5) prints only rising UVLO (2.4/3/3.5 V) and hysteresis (230 mV).
Section 6.4 Thermal Information (p.4) specifies RthJA = 53.7 C/W for DGN-8 (recorded), contradicting p.15 text which states 60 C/W.
