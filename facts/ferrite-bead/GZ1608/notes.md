Downloaded genuine Sunlord specification (`SPEC No.: GZ110000`, Rev. `01`, 16 pp.) from `static.chipdip.ru`; no effective date is printed on p1 (PDF metadata CreationDate 2011-11-22, ModDate 2016-12-06).
`source.csv` lists all 32 `GZ1608` (`1608 [0603]` case) orderable parts from Appendix A (p7–p8); `GZ0603`/`GZ1005`/`GZ2012`/`GZ3216` parts in this PDF are other cases and are excluded.
Case name `0603` denotes imperial 0603 / Sunlord metric `1608` (`1.6×0.8×0.8 mm`, p2); `land_outer` is not printed directly (only inner gap `A`, pad length `B`, pad width `C`, all `0.60~0.80 mm`). Terminal wraps full width `W` (`0.8±0.15 mm`, Fig. 4-1/4-3), so `lead_width` is `0.65,0.8,0.95 mm`.
`operating` temperature `-55C..125C` is for bare chips (p2 sec 3.1); storage in packaging is `-10°C~+40°C`, `RH 70% Max.` (sec 3.2). Standard packing code `T` is `4K` pcs/reel paper tape (p5 sec 6.1).
`Ir` is defined as DC current causing 20 °C surface temperature rise over `Ta` (p3 sec 5.3.3.d); no separate ambient rating is printed for `Ir`.
Derating above +85 °C (p3 sec 5.3.3.e, curves from 1.5/2.0/2.2 A down to 1 A at 125 °C) applies only to beads rated `1000mA over` — not to 200 mA `GZ1608D601TF`/`GZ1608D102TF`, so `amps_hot` is `-`.
`impedance_ghz` is `-` because 1 GHz impedance is not tabulated and `forms.md` does not mark it `curve`; on p12 plots at 1000 MHz, `Z` is roughly ~330 Ω (`GZ1608D601TF`, peak ~970 Ω near 300 MHz) and ~340 Ω (`GZ1608D102TF`, peak ~1430 Ω near 200 MHz).
Material codes `D`/`E`/`U` differ in impedance-vs-frequency sharpness (p9 comparison plot); `GZ1608E601TF` shares the same 600 Ω / 0.45 Ω / 200 mA table values as `GZ1608D601TF` (`differs=-`).
`GZ1608D110TF` and `GZ1608U100TF` specify impedance as `0~15 Ω` with no nominal single value (`impedance=0..15ohm` in `source.csv`).
Note minor numbering typo in Appendix A p7: both `GZ0603` and `GZ1005` headings are labeled `I.`.
