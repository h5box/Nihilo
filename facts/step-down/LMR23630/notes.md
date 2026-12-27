VIN minimum contradiction: 7.3 Recommended Operating Conditions (p.6) and 7.5 (p.7) give 4..36 V, while Section 10 Power Supply Recommendations (p.28) says 4.5..36 V for the HSOIC package and 4..36 V for WSON.
Absolute max notes (p.6): SW to PGND allows -5..42 V for <10 ns transients; VCC to AGND max is 5.25 V in shutdown mode; BOOT to SW is -0.3..5.5 V (relative to SW, so `absolute` left `-` and `over-supply` high is 5.5 V).
`on_time_least` (60 ns typ, 90 ns max) on p.9 is labeled "WSON package", while p.1 and p.16 give 60 ns typ generally without package qualifier.
`frequency_range` (200..2200 kHz) is via external SYNC clock on EN/SYNC (p.9); HSOIC-8 (DDA) has no RT resistor pin.
`quiescent_current` (75 uA typ, p.7) is specified for PFM mode only (`LMR23630ADDAR`); left `-` for FPWM version (`LMR23630AFDDAR`).
`enable_fall` left `-`: p.7 prints VEN_HYS = 0.4 V typ (no falling threshold row), while p.15 text states less than 1 V typ shuts down the device; `enable_current` is 10 nA typ / 100 nA max at VEN=2 V (1 uA max at VEN=36 V, p.7).
`output_capacitor` (150 uF at VOUT=3.3 V, 400 kHz, Table 9-1 p.21) is after derating (footnote 3, p.22); `boot_capacitor` is 0.47 uF (p.24, p.21; p.5 also mentions 100 nF or 470 nF).
`case.csv` `land_below_across`/`land_below_along` use the copper pad dimensions (2.95 x 4.9 mm, Note 9, p.43), not the solder mask opening (2.71 x 3.4 mm).
Package Option Addendum (p.33) also lists tube variants LMR23630ADDA and LMR23630AFDDA; .A, .B, and G4 lead-finish variants are excluded per forms.md rule 2.
