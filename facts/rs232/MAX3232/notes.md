Orderable TSSOP-16 (PW) variants: MAX3232IPWR (Active, -40C..85C, reel 2000), MAX3232CPW (Obsolete, 0C..70C, no packing), and MAX3232CPWR (Active, 0C..70C, reel 2000); .A, E4, G4, and G4.A plating variants are omitted per rules.
esd-bus is -: Section 6.2 gives HBM only (15000 V on RIN, DOUT, GND; 3000 V on all other pins, so esd-hbm = 3000V) and 1000 V CDM, with no IEC 61000-4-2 rating.
limits.csv ambient (-40C..85C) applies to the listed MAX3232IPWR; MAX3232CPW and MAX3232CPWR are rated 0C..70C.
limits.csv operating VCC is 3V..5.5V (Table 6.3 splits 3.3 V = 3..3.6 V and 5 V = 4.5..5.5 V; p1, p3, p9, and p12 state 3..5.5 V overall). DIN1/DIN2 accept 5 V logic at 3.3 V supply.
limits.csv max for ROUT1/ROUT2 is 1.6 mA (VOL test current IOL on p6; IOH is -1 mA for VOH). No power dissipation rating (watts) is printed.
Section 6.1 also lists V+ - V- max 13 V (not pin-to-GND) and omits C1+, C1-, C2+, C2-.
receiver_rise and receiver_fall use the first line (VCC = 3.3 V: VIT+ 1.5/2.4 V, VIT- 0.6/1.2 V); at VCC = 5 V, VIT+ is 1.8/2.4 V and VIT- is 0.8/1.5 V.
pump_capacitor is row 1 of Table 9-1 (3.3 V ± 0.3 V: C1-C4 = 0.1 uF). For 5 V ± 0.5 V, C1 = 0.047 uF and C2-C4 = 0.33 uF; for 3..5.5 V, C1 = 0.1 uF and C2-C4 = 0.47 uF.
data_rate is 150 kbit/s min and 250 kbit/s typ (Table 6.8); open RIN inputs drive ROUT high (Table 8-2). No shutdown mode or FORCEON/FORCEOFF pins exist, although Section 9.2.2 (p12) mentions them.
