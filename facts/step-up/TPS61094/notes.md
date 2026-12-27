SLVSFH6C omits the exposed thermal pad (13) from Table 5-1 (p3); Figures 10-1/10-2 (p30-31) tie it with vias to the bottom GND plane, so it is `EP` (`ground`).
`SUP` is `analog`: Table 5-1 calls it an input to sense supercap voltage and p12 shows it feeds sense/UVLO (power flows via SW/L1); Table 6.3 lists VSUP 2.0-5.4 V and CSUP >= 2.2 uF.
p1 Features contradicts EC p6: HS FET 140 mohm vs 150 mohm and bypass FET 100 mohm vs 120 mohm at VOUT=5.0 V (180/150 mohm at 3.6 V); EC p6 values used.
Output range: Table 6.3 (p4) lists VOUT 1.8-5.4 V while EC p5 and Table 7-1 (p11) give 2.7-5.4 V (16 OSEL options); p5 used for `output_range`.
`output_capacitor`: Table 6.3 (p4) lists 20-30 uF effective, vs p23 text 4-1000 uF effective and p1/p21 3x22 uF; p23 text notes 10 uF input cap vs Table 6.3/p21 2.2 uF.
`V_EN_H` is a MAX (0.58 V for VOUT>1.8 V; 1.0 V for VOUT<1.8 V) and `V_EN_L` a MIN (0.2 V; 0.45 V), so `enable_rise`/`enable_fall` are filled (first line, VOUT>1.8 V) per forms.md s9.
`VIN_UVLO` has no falling spec (runs down to 0 V after startup if SUP/VOUT stay up); `VSUP_UVLO` is 0.85 V typ rise / 0.6 V typ (0.7 V max) fall, `VOUT_UVLO` 1.6-1.8 V rise / 1.5-1.7 V fall (p5).
`disconnects` is `yes` in true shutdown (EN=0, MODE=1); EN=0, MODE=0 is forced bypass (connects VIN to VOUT, 2 nA typ / 50 nA max).
Abs Max (p4) also allows SW spikes -0.7 to 8 V (10 ns) and -0.7 to 9 V (1 ns); EC IQ, ISD, VIN_UVLO, REN, and IEN_LKG are specified at TJ up to 85 C.
`shutdown_current` uses VIN pin (100/550 nA; SUP pin 100/250 nA, p5); `ICHG` sets Buck charging current (2.5-600 mA), not Boost `I_SW_LIM`; `ISS` (p6) is 300 mA typ / 500 mA min; p39 typo "EXPOSDE METAL".
