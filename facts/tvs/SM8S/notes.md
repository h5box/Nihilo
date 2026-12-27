NRND: p.1 banner marks SM8S10A thru SM8S43A Not For New Designs (alternative: SM8S10AHM3 thru SM8S85AHM3).
Ordering suffixes: p.2 lists base types SM8S10A..SM8S43A; only SM8S10AHE3_A/I is printed in full (p.3 example: H=AEC-Q101, E3=Pb-free RoHS non-halogen-free, _A=revision code per p.1, /I=750 pcs 13" reel, anode toward sprocket hole).
`SM8S24AHE3_A/I` and `SM8S33AHE3_A/I` are constructed from the ordering key; `SM8S24A`/`SM8S33A` are industry-grade base types on p.2.
`watts` is `-` per forms.md (excludes "infinite heatsink"): p.1 gives PD=8.0 W "on infinite heatsink at TA = 25 °C".
Misprint on p.1: MAXIMUM RATINGS references `(fig. 1)` for PD derating, but Fig. 1 (p.4) is Peak Pulse Power Derating; Fig. 2 is Power Derating (8.0 W at TA=25 °C to 0 W at 175 °C).
Other ratings not in form: PPPM=5200 W (10/10000 us, p.1), IFSM=700 A (8.3 ms half-sine, p.1), RthetaJM=0.35 C/W (JEDEC 51-14 TDIM, p.2), ISO7637-2 surge (p.1; no IEC 61000-4-2/HBM).
Reverse leakage at VWM is also rated at TJ=175 C (150 uA max for SM8S11A..SM8S43A, 250 uA max for SM8S10A); `reverse` uses the first (TA=25 C) column.
`capacitance_curve` read from p.5 Fig. 7 blue curve (at VWM, TJ=25 C, f=1.0 MHz, Vsig=50 mVp-p): ~2870 pF at 24 V, ~1980 pF at 33 V.
DO-218AB polarity: Lead 1 is cathode (K), Lead 2/Metal Heatsink is anode (A); heatsink dims in `below_*`; asymmetric mounting pads in `lands.csv`.
`source.csv` `ambient` is `-`: no ambient operating range in ordering table or recommended conditions (only TJ, TSTG = -55 to +175 C on p.1).
