Mirror source from `datasheet.lcsc.com` (`C133123`, byte-identical to `static.chipdip.ru/lib/917/DOC012917296.pdf`); `optoelectronics.liteon.com` rejected automated requests (WAF page) and was not retried.
Cover page prints `DS70-2009-0016`, `Rev. B`, `Effective Date: 10/27/2016`; inner pages 2-16 carry `LTV-2x7 series` / `BNC-OD-FC002/A4` / `Rev. : -`.
Task note `narrow, 125 C` refers to `TJ = 125 C` (both LED and phototransistor, p.7); operating ambient `Topr` is `-55..110 C` (p.7).
`LTV-227` (8-pin) and `LTV-247` (16-pin) share this datasheet and are omitted as different packages; naming-rule examples on p.16 (`LTV-217-TP-A-G`, `LTV217TPA-V-G`) omit `TP1` in this Rev. B sheet, though `TP1` appears in other revisions.
`case.csv` `height` is `-` because total seated height from the board is not printed; p.3 prints body thickness `2.00±0.2 mm` and standoff `0.12±0.1 mm` separately (lead thickness `0.20±0.05 mm`, shoulder-to-shoulder `5.30±0.3 mm`).
`light_curve` (Fig. 3, p.10) labels the rightmost curve `30°C`, which is a misprint for `-30°C`; the `25°C` curve is 4th from left (`1.06`, `1.12`, `1.19 V` at `1`, `5`, `20 mA`).
`transfer_over_temperature` (Fig. 13, p.12) reads the `IF=5mA` curve (lighter grey) to match the `transfer` test current (`if=5mA`).
`fall_time_weak` is `-` because Fig. 16 (p.12) plots `Toff` (~49 us at 10 kohm), `Ts` (~30 us), and `Ton` (~2.4 us) with no separate `tf` curve; Fig. 16 also labels `RL = 1.9kΩ` in the legend despite RL being the x-axis, and disagrees with Table 4.2 (`Ts=25us`, `tOFF=40us` at `RL=1.9kohm`).
Other ratings on p.7-8: `VECO=7V`, `IFSM=1A`, `P_LED=70mW`, `PC=150mW`, `Riso=5e10 ohm min` (1e11 typ) at 500 VDC, `Cf=0.6pF typ / 1pF max`, `T_ON=3us / T_OFF=3us` at `RL=100ohm`, `t_ON=2us / Ts=25us / t_OFF=40us` at `RL=1.9kohm`.
