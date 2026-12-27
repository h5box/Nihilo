Genuine Nexperia datasheet fetched from LCSC (skipping nexperia.com); Table 7 (p. 9) ID is PESD5V0S1BA v.6 (26 April 2024, non-automotive; supersedes v.5).
Table 3 (p. 2) prints base type PESD5V0S1BA without the ,115 packing suffix; packing quantity is not stated in this document.
Table 2 (p. 2) names pins 1=K1 and 2=K2 (back-to-back bidirectional diode, marking bar on pin 1); pins.csv uses P and N per forms.md tvs.
Table 5 (p. 3, Absolute Maximum Rating System) gives Tamb=-55 to 150 C (not in Ordering/recommended conditions, so source.csv ambient='-'), Tj max=150 C (no min printed), and pulse PPPM=130 W (8/20 us) with no steady watts or theta-ja.
dynamic_ohms='-' because no high-current/TLP RDYN is printed; Table 6 (p. 4) prints Rdiff=50 ohm max at IR=1 mA, Tamb=25 C (differential resistance at breakdown).
capacitance_curve=- because Table 6 (p. 4) prints diode capacitance directly (35 typ / 45 max pF at VR=0 V, 1 MHz).
case.csv pitch=- (single lead per side on Fig. 9, p. 7; Table 3 text on p. 2 says 1.3 mm pitch).
case.csv land dims use Fig. 10 reflow solder lands (p. 8): 2.2 centres and 0.6 x 0.6 copper pads (0.5 x 0.5 is solder paste; 3.05/2.1/1.65/0.95 are occupied area). Fig. 11 wave footprint is 2.9 centres, 1.5 x 1.2 pads.
