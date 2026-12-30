Body (p1-39) is SLVSCM2D, rev D, December 2019; TI appends Package Option Addendum (10-Nov-2025, p40) and PWP0014K drawing (4229706/B 12/2023, p44-46).
Form covers TPS1H100BQPWPRQ1 (Version B, CS analog output on pin 14); TPS1H100AQPWPRQ1 (Version A, open-drain nST) is listed second in source.csv.
`status_delay`: p7 `t_ol,off` (600 µs TYP, off-state open-load deglitch) applies to both versions (Fig 3 p8 shows CS rising to VCS,H); `t_ol,on` (700 µs) and `VST` (0.4 V) are Version A only and excluded.
`shutdown_release`: p7 lists `TSD=175 °C`, `TSD,rst=155 °C` (Thermal shutdown status reset), and `Thys=10 °C`; per p23 §7.3.4.5 output auto-recovers at `TSD - Thys` (1/2 current limit) while fault signal and full current limit clear only below `TSD,rst` (155 °C).
`absolute`: p4 §6.1 VS lists only transient 48 V (`t < 400 ms`) and -18 V (`t < 60 s`), so VS is `-,-`; OUT is not listed. Note p4 footnote 3 says min -0.3 V, contradicting CS MIN -2.7 V.
`limit_constant`: 2466 V from `ICL = VCL,th/RCL = Iout/KCL` (p19 Eq 2, p33 Eq 12: `1.233 V * 2000 = 2466 V`).
`on_ohms`: p6 `VS > 5 V` gives 80 mΩ TYP at 25 °C and 166 mΩ MAX at 150 °C; `VS = 3.5 V` gives 120 mΩ MAX at 25 °C only.
`land_below_across`/`land_below_along`: p45 copper pad (`METAL COVERED BY SOLDER MASK`) is (3.4) x (5) mm (Note 9); green solder-mask opening is (2.6) x (2.59) mm.
