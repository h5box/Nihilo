Genuine datasheet PESD1CAN_4 (Rev. 04, 15 February 2008, 12 pages) under pre-spinoff brand NXP Semiconductors, served by LCSC for PESD1CAN,215 (C15771); Nexperia lists the same Rev. 04 product data.
source.csv: Table 3 (p. 2) prints type number PESD1CAN (SOT23); Table 9 (p. 8) lists packing suffixes -215 (reel 3000) and -235 (reel 10000, omitted from source.csv because suffix is keyed separately). ambient -65C..150C is from Table 5 Tamb (p. 2).
pins.csv: Table 2 (p. 2) names pins cathode 1 (K1), cathode 2 (K2), and common cathode (K); all are passive because the two bidirectional TVS diodes are symmetric with no explicit GND pin name.
limits.csv: watts (steady dissipation) and theta-ja are not printed (PPP = 200 W at tp = 8/20 µs is a pulse rating, put in pulse_power); junction has only max 150 °C (Table 5, p. 2).
limits.csv: esd-contact is 23 kV max (Table 6, p. 3, ten non-repetitive IEC 61000-4-2 pulses; Table 7 gives compliance > 8 kV contact / > 15 kV air); esd-hbm is 10 kV max (Table 6, MIL-STD-883 HBM).
values.csv: reverse IRM typ is printed as < 1 nA alongside max 50 nA (Table 8, p. 4); typ is left `-` with only max 50 nA recorded.
values.csv: capacitance_curve is `-` because Table 8 prints capacitance at VR = 0 V (11 pF typ, 17 pF max); Fig. 5 (p. 5) shows Cd at 24 V is roughly 5 pF.
values.csv: dynamic_ohms records rdif differential resistance 300 Ω max at IR = 1 mA (Table 8, p. 4), not a TLP clamping dynamic resistance.
case.csv: Fig. 9 (p. 8) prints pin 1-to-2 spacing 1.9 mm; pitch is recorded as 0.95 mm per forms.md ("0.95 for every SOT-23, also the one with three leads").
case.csv: Fig. 10 reflow footprint (p. 9, not Fig. 11 wave) uses copper solder lands: land_outer = 2.70 mm, land_inner = 1.30 mm, land_width = 0.60 mm; vertical 0.60 (3x) is solder paste height (not copper pad length, which is unprinted) and 2.50 is outer-to-outer across pads 1-2 (not land_pitch), so land_length and land_pitch are `-`.
