Official Toshiba PDF downloaded from `docget.jsp?did=36714`: although the URL filename contains `20230522` and the webpage labels it `[May,2023]`, the PDF header/footer inside is `2026-04-07`, `Rev.11.0.A` (©2026 Toshiba, 11 pp).
Orderable `TLP172AM(TPL,E` (and all 5 other p9 orderables) literally omits the closing parenthesis; `V4` suffix denotes VDE EN 60747-5-5 approval option. `Magazine (125 pcs)` is recorded as `tube 125`.
General ratings (§6/§7, p3) are used per rules; UL 508 ratings (§8/§9, p4) are stricter: `Tj=105 C`, `Topr=-40..85 C` abs / `-20..85 C` rec, `IF=5..7.5..19.5 mA` and `ION=325 mA max` at `Ta=60 C`.
`ambient` is `-40..100 C` from §7 recommended conditions (p3); §6 absolute max `Topr` is `-40..110 C`. `peak-amps=1.5 A` is for `t=100 ms, duty=1/10`; LED pulsed `IFP=1 A` (`100 us, 100 pps`).
`derating=5.0 mA/C` is printed as `-5.0 mA/°C` for `Ta >= 25 C` (p3, §6); LED `IF` derates at `-0.3 mA/°C` and output power `PO=300 mW` at `-3.0 mW/°C`.
`capacitance=20 pF` (`COFF`, V=0 V, f=1 MHz) and `on_time`/`off_time` tested at `RL=200 ohm, VDD=20 V, IF=5 mA` (p5). Isolation capacitance `CS=0.8 pF` typ; isolation resistance `RS=5e10 ohm min` (`10^14 typ`, 500 V).
Clearance is `5.0 mm min` and internal isolation thickness `0.2 mm min` (Table 3.1, p1). Isolation test voltage `3750 Vrms min` for AC 60 s (p3, p5).
`case.csv` (`SO6-4`, Toshiba `11-4M1S`, weight 0.1 g typ): `height=2.0..2.1..2.2 mm` is the body thickness; standoff is `(0.1) mm` (not added per rules) and lead thickness is `(0.15) mm`. No land pattern is printed.
Pins 2 and 5 are absent (4-pin SO6); `S1` (pad 4) and `S2` (pad 6) are bidirectional back-to-back MOSFET drains. Device is ESD sensitive (p3).
