Datasheet header flags SM8S10A thru SM8S43A as "Not For New Designs" (alternative: SM8S10AHM3 thru SM8S85AHM3).
Page 3 prints only SM8S10AHE3_A/I as an ordering example (`_A` revision code per p. 1, `/I` = 750 pcs 13" reel); SM8S24AHE3_A/I and SM8S33AHE3_A/I inherit `reel 750`, while other SM8SxxA base types from p. 2 have packing `-`.
Pinout: page 1 states heatsink is anode, page 5 labels Lead 1 (small tab) and Lead 2/Metal Heatsink, so pad 1 is K and pad 2 is A.
`watts` is `-` because page 1 rates PD=8.0 W "on infinite heatsink at TA = 25 °C" (note p. 1 cites "(fig. 1)" though Fig. 2 is the Power Derating Curve); RthetaJA=55 C/W (JEDEC 51-2A, FR4, 2 oz.), RthetaJM=0.35 C/W (JEDEC 51-14).
Page 1 also gives PPPM=5200 W for 10/10 000 us and IFSM=700 A (8.3 ms); `peak-amps` and `pulse_power` use 10/1000 us to match the page 2 IPPM table.
`reverse` ID uses the TA=25 °C max column (10 uA) per rule 6c/6d; the TJ=175 °C max column is 150 uA for both SM8S24A and SM8S33A.
`capacitance_curve` is read from Fig. 7 (VWM-bias blue curve, log scale, TJ=25 °C, f=1.0 MHz, Vsig=50 mVp-p): ~2860 pF at 24 V and ~1980 pF at 33 V; `alphaT` is 0.087 %/C (24A) and 0.091 %/C (33A).
`esd-contact` and `esd-hbm` are `-` (ISO 7637-2 is mentioned on p. 1 without a numeric rating); `ambient` in source.csv is `-` (p. 1 gives TJ, TSTG = -55 to +175 °C).
DO-218AB has asymmetric pads (`lands.csv` used, `land_*` in `case.csv` are `-`); `below_across` (8.7–9.3 mm) is the dashed underside heatsink length and `tab_length` (9.7–10.3 mm) is the full heatsink flange length; `below_along` is not separately dimensioned.
