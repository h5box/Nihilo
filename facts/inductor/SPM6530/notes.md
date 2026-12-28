Downloaded from `static.chipdip.ru` (TDK official catalog sheet dated August 2016, footer `20160825 / inductor_commercial_power_spm6530_en`, 9 pages); `product.tdk.com` returned 403 and Farnell timed out.
All 10 SPM6530 order numbers share the same 7.1x6.5x3.0 mm package; `source.csv` lists the 3 requested parts first followed by the 7 remaining values from p.6 (0.25 to 6.8 uH).
`limits.csv` and `values.csv` give the printed typ `Itemp` (`amps`, 40 C self-heating rise) and typ `Isat` (`peak-amps`, 20% inductance drop) for the 3 listed numbers; datasheet prints no max current, voltage rating, or SRF table value.
Operating temperature (`-40C..125C`, p.3) explicitly includes self-temperature rise; storage temperature (`-40C..125C`) is after PCB mounting. Weight: 0.656 g, reel: 1000 pcs/reel (330 mm reel, 16 mm tape, p.9).
`inductance` is measured at 100 kHz (Keysight 4284A); `resistance` uses ADEX AX-111A. Cleaning agents cannot be used (p.6).
Outline (p.5) prints `7.1+-0.3`, `6.5+-0.3`, `3.0 max`, terminal `1.55+-0.3 x 3.2+-0.3`, reference inner gap `(3.8)`, and standoff `(0.15)`; `span` and `body_across` both record `6.8/7.1/7.4 mm`.
Recommended land pattern (p.5) prints inner gap `3.7 mm`, pad length `1.85 mm`, pad width `3.4 mm` (`land_centres` and `land_outer` are not printed).
