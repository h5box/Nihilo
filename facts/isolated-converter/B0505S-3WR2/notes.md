Maker legal name on footer: 兴宁市易成电子科技有限公司 (EVISUN). Rev V1.0 printed; no printed date (PDF metadata Title has `20220331`, CreationDate `2023-07-10`).
`source.csv` lists only the 5 V input variants (`B0503S`..`B0524S-3WR2`); `BXXXXS-3WR2` is a custom-order placeholder.
Contradiction on operating temperature: p.1 bullet says `-40..+105 °C`, p.2 table says `-40..+85 °C` (`≥85 °C` derate, see Fig. 2), while Fig. 2 (p.4) derates linearly from 100% at `71 °C` to 50% at `85 °C` (0% above `85 °C`). `limits.csv` `ambient` stops at `71C`.
Page 1 bullet says efficiency up to `85%`, while the p.1 table gives `82/87%` for `B0505S-3WR2` (and `84/88%` for 9-24 V outputs); bullet `4 mA` no-load is for 12-24 V inputs, 5 V input is `6 mA` typ (p.2).
No absolute max / surge input voltage is printed in this PDF.
Isolation is `1500 VDC` for 1 min (`<1 mA`); also `3000 VDC` for 1 s (p.3).
Page 2 footnote 1 defines nominal Vout at nominal Vin and full load, while Fig. 1 (`其他输出`, p.3) puts Typ at `-2.5%` at 100% load (Min `-7.5%`, Max `+2.5%`).
Pins are `1, 2, 4, 6` (positions 3 and 5 absent, so `lands.csv` is included on 2.54 mm grid, `∅1.00 mm` holes); pin table `2)引脚定义` (p.4) names them `Vin, GND, 0V, +Vo` (Figs. 3-4 label pin 1 `+Vin`).
Lead cross-section `0.5 x 0.3 mm` (pin-1 offset `2.21 ± 0.50 mm`, row offset `0.9 mm`, pin length `4.10 mm`); notes give terminal tol `±0.10 mm`, unstated tol `±0.25 mm` (p.4).
Recommended caps (p.4 Table 1): Cin `4.7 uF/16 V`, Cout `10 uF/16 V`; p.5 advises `5-10%` dummy load if load `<10%`; default test `Ta=25 °C`, `RH<75%`.
