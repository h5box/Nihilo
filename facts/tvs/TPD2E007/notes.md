ESD contact contradiction: p4 §6.3 table (and p1 Features) give ±8 kV IEC 61000-4-2 contact (esd-contact=8000V), whereas p6 §7.3.1 text says ±12 kV contact (±15 kV air-gap matches everywhere).
watts is -: §6.1 (p4) gives continuous PD 218 mW for DCK at TA=70 C, not 25 C ambient.
junction uses §6.1 Abs Max TJ max 150 C (no min printed; §6.4 gives TA -40..85 C only, no TJ).
peak-amps 4.5 A (8/20 us) comes from §7.3.2 text (p6) and p1 Features (not in §6 tables).
pulse_power 170 W (8/20 us) comes from §8.2.2.2 text (p7, Application section, marked non-specification; Table 1 lists 150 W as the example RS-232 design requirement).
clamp is - (no clamping voltage table; p5 Figs 1-2 show 8 kV/-8 kV IEC clamping waveforms without IPP).
capacitance_curve is - (capacitance is tabulated on p5: 10/15 pF at 2.5 V, 10 MHz; p5 Fig 3 plots only 0..5 V, not the 13 V stand-off). Footnote (1) on p5 erroneously states VCC=5 V (part has no VCC pin).
pitch and land_pitch are 0.65 mm (smallest step between leads along the row per forms.md; spacing between pins 1 and 2 is 1.3 mm).
p10 addendum lists only TPD2E007DCKR in SC70 (DCK) | 3 (.A/.B plating suffixes and obsolete YFM 4-bump PicoStar variants omitted).
