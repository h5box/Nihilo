Maker legal name on footer: 兴宁市易成电子科技有限公司 (EVISUN). Rev V1.0 printed; no printed date (PDF metadata Title has `20210902`, CreationDate `2023-07-10`).
`source.csv` lists only the 24 V input variants (`B2403S`..`B2424S-1WR3`); `BXXXXS-1WR3` is a custom-order placeholder.
No continuous absolute max input voltage is printed; `输入冲击电压` (input surge/impulse) is `-0.7` to `30 Vdc` with no duration printed (p.2).
Operating ambient is `-40..+105 °C` with linear derating from 100% at 85 °C to 80% at 105 °C (p.3, Fig. 2 p.4); `limits.csv` `ambient` stops at `85C`.
Isolation is `1500 VDC` for 1 min (`<1 mA` leakage); also rated `3000 VDC` for 1 s (p.3).
Page 2 footnote 1 defines nominal Vout at nominal Vin and full load, while Fig. 1 (`其它输出`, p.3) puts Typ at `-2.5%` at 100% load (Min `-7.5%`, Max `+2.5%`).
Pin names follow pin table `2)引脚定义` (p.4: `-Vin`, `+Vin`, `-Vout`, `+Vout`); Figs. 3-4 label them `GND`, `+Vin`, `0V`, `+Vo`.
SIP-4 lead cross-section `0.50 x 0.30 mm` (pin-1 edge offset `2.03 ± 0.50 mm`, row offset `0.9 mm`, pin length `4.10 mm`); notes give terminal tolerance `±0.10 mm`, unstated tolerance `±0.25 mm`, recommended PCB hole `∅1.0 mm` on 2.54 mm grid (p.4).
Recommended external caps (p.4 Table 1): Cin `1 uF/50 V`, Cout `10 uF/16 V`; p.5 advises a `5-10%` dummy load if load `<10%`. Default test condition: `Ta=25 °C`, `RH<75%`.
