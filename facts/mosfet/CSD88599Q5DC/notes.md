Original release April 2017 (SLPS597D revised June 2024); Addendum p20 (8-Nov-2025) lists CSD88599Q5DC.B and CSD88599Q5DCT.B, omitted per TI `.B` plating-variant rule. Both DC (reel 2500) and DCT (reel 250) share DMM0022A VSON-CLIP-22.
Half-bridge power block containing 2 N-channel MOSFETs (high-side + low-side); Table 8-1 (p19) pin names used (`GH`, `SH`, `VSW`, `PGND`, `NC`, `GL`, `VIN` on pad 27=`EP`). Top exposed heat slug (`PGND`, p1/p24) is for a heatsink, not a PCB pad.
`amps` is 40A RMS motor winding current (Sec 4.2, p3, header TJ=25C) and `watts` is 12W PD (Sec 4.1, p3, header TJ=25C); no separate TA=25C or TC=25C continuous current is printed.
`junction` uses Sec 4.2 Recommended Operating Conditions `TJ` max 125C (no min printed -> `-`); Sec 4.1 lists abs max operating junction/storage `-55C` to `150C` (matching Addendum Op temp). `peak-amps` 400A is single pulse <=100us (Sec 4.1, p3).
`theta-ja` is 50 C/W max on 1 in2 2 oz Cu (Sec 4.4, p3; min Cu is 125 C/W). `theta_jc` is 1.1 C/W at VIN pin bottom pad (Sec 4.4, p4; top of package RthetaJC is 2.1 C/W).
`VDD` recommended gate drive is 4.5-16V; `VIN` recommended input is max 54V (42-54V requires RC snubber, Sec 4.2 p3). `EAS` is 448 mJ (ID=95A, L=0.1mH, p3).
`Qg(th)` is 6.3 nC, `Qrr` 172 nC, `trr` 36 ns (p4). `on_ohms_hot` has no table row (only curves).
`lands.csv` provided for asymmetrical DMM0022A footprint (p25, top view, counter-clockwise pins 1-22 + corner NC pads 23-26 + EP pad 27); `land_*` left `-` in `case.csv`.
On p25, pads 3-11 (VSW) and 12-20 (PGND) are solder-mask-defined strips bridged under solder mask (0.05 mm min overlap); individual lead positions are listed at 0.7 x 0.25 mm. Thermal vias (0.2 mm) are optional (Note 6).
