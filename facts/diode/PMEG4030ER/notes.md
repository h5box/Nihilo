Package is CFP3 (SOD123W), not CFP5 (SOD128); Fig. 14 nominal body from Table 3 is 2.6 x 1.7 x 1 mm.
Fig. 15 reflow footprint (issue 20-02-28) has symmetric 1.2 x 1.2 mm copper lands (paste 1.1 x 1.1, resist 1.4 x 1.4, stencil 0.1 mm) on 2.8 mm centres; Fig. 16 wave footprint is slightly asymmetric (3.0 x 2.4 vs 3.15 x 2.55 mm).
Table 3 prints only PMEG4030ER (without ,115 packing suffix) and gives no reel quantity.
Table 5 lists IF(AV) = 3 A first at Tamb <= 40 C (Al2O3 ceramic PCB) and second at Tsp <= 130 C (solder point, also in Table 1); amps_temperature records the first line (40 C ambient).
Table 5 Ptot and Table 6 Rth(j-a) are 0.57 W / 220 K/W (FR4 std footprint, recorded), 0.95 W / 130 K/W (FR4 1 cm^2 cathode pad), and 1.8 W / 70 K/W (Al2O3 ceramic PCB).
Table 6 prints Rth(j-sp) = 18 K/W max at soldering point of cathode tab (recorded as theta_jl).
Table 7 Cd at f = 1 MHz is 250 pF at VR = 1 V (recorded, first line) and 95 pF at VR = 10 V.
Fig. 5 (IR vs VR) has no 100 C curve, so reverse_curve uses 85 C (nearest to 100 C) and 25 C at VR = 8 V (VR max / 5).
Table 8 rev. 4 (23 January 2023) removed "AEC-Q101 qualified" from features and benefits; automotive variant is PMEG4030ER-Q.
