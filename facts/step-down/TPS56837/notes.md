Table 5.1/5.3 specify TJ = -40 C to +150 C (p4); ambient uses POA Op temp (-40 to 150 C, p27) per forms.md.
SW abs max transient rating (<10 ns) is -5 V to 35 V (p4); PGND and AGND abs max are -0.3 V to 0.3 V (omitted as grounds).
Table 5.4 (p5) lists JEDEC RthetaJA = 68.1 C/W, effective 4-layer EVM RthetaJA = 30 C/W, RthetaJC(top) = 40.4 C/W (no RthetaJCbot).
Table 5.5 (p5) gives VIN UVLO hysteresis = 550 mV (4.2 - 3.65 V), contradicting p14 text which says 500 mV.
ILS_OCL has two MODE-selected options (p5, p13): ILIM-1 = 6/7.2/8.5 A (recorded) and ILIM = 8/9.6/11.1 A.
EN has IEN_PULLUP = 1 uA at VEN = 1.1 V (float enables) and IEN_HYS = 3 uA at VEN = 1.3 V (enable_current).
PG upper window thresholds (p6) are 110% falling / 115% rising of VFB; tUVP_WAIT = 256 us; tUVP_HICCUP = 10.5 x tSS (unit column prints s).
Table 7-2 (p19) at 1200 kHz / 5 V prints a typo "1100-200" for C10 (150 pF typ); Fig 7-1 (p17) uses 2 x 10 uF CIN + 0.1 uF C3.
TPS56836 is Out-of-Audio (OOA) mode (no exact word in light_load) and TPS56838 is FCCM (light_load=fixed, IQ = 370 uA).
RPA0010A (p32) is an irregular HotRod QFN so lands.csv is used; pad 8 (VIN) is a 0.4 x 2.1 bar plus three 0.56 x 0.25 side fingers.
