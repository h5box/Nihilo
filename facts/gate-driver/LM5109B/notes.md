Inputs HI/LI are given as thresholds (VIL 0.8 V min / 1.8 V typ, VIH 1.8 V typ / 2.2 V max, p5), so recorded as input_fall / input_rise rather than input_low / input_high.
HO abs max (p4) is VHS-0.3 to VHB+0.3 V (only the upper HB-referenced over-supply offset fits one counts_from row per forms.md); HS negative transients must stay above VDD-15 V (footnote 2); HS slew rate 50 V/ns max.
Independent HI/LI inputs have no interlock or dead-time (Tables 1-2 p9-10 show both outputs high when HI=LI=H and supplies are above UVLO).
p5-6 EC typ values are at 25 C while min/max span -40 to 125 C; note p5 prints RthetaJC(bot) as blank for D (SOIC-8) since it has no exposed pad.
p6 Figure 1 mislabels the falling-edge propagation delay arrows as tHPLH instead of tHPHL/tLPHL.
p18 also lists WSON (NGT) variants LM5109BSD/BSDX not included in source.csv; p26 D0008A controlling dimensions are inches with millimetres in brackets (taken in mm).
