Two 28-pin HTSSOP PowerPAD outlines are attached: PWP0028C (p.24-25, first printed, recorded per rule 6d) and PWP0028V (p.27-28, differing in lead_width 0.17..0.30 mm and exposed pad 2.24..2.94 x 4.92..5.62 mm).
On the board layout (p.25), the solder-mask-defined thermal pad copper is 3.4 x 9.7 mm (Note 9, identical on p.28, recorded for land_below_across/land_below_along), with a 3.1 x 5.18 mm solder mask opening (2.94 x 5.62 mm on p.28).
Section 6.1 (p.5) gives Continuous motor drive output current 0..2.5 A (amps=2.5A) and Peak motor drive output current t < 1 us as "Internally limited" (peak-amps=-); p.1 Description mentions 2.5 A peak / 1.75 A RMS per H-bridge at 24 V and 25 C.
Section 6.1 (p.5) allows +/-1 V transients for <25 ns on ISENSEx (steady-state +/-0.8 V recorded) and omits abs max voltages for CP1/CP2/VCP, AOUT1/2, BOUT1/2, and V3P3OUT. Section 6.3 footnote (2) notes VREF is operational 0..1 V with degraded accuracy (table prints 1..3.5 V).
high_ohms and low_ohms record the 25 C row (0.2 ohm typ, p.6); at TJ = 85 C both are 0.25 ohm typ / 0.32 ohm max.
wake_time (1 ms typ) comes from Section 7.4.5 text (p.12: "approximately 1 ms").
Logic-level inputs (IIH 33 uA typ / 100 uA max at 3.3 V) suggest internal pull-downs, but no pull-down resistance or direction is printed in the datasheet, so input_ohms and input_pull are `-`.
