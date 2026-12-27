Source is the genuine EGmicro Chinese PDF (`EG2133 芯片用户手册`, header `数据手册 V1.0`, dated 2017年08月16日); the English product page labels the same URL `V1.2.pdf` (last-modified 2026-08-17).
No order-number table, recommended operating temp, junction temp, watts, theta-ja, esd-hbm, or land pattern is given; `limits.csv` `ambient` (-40C..125C) comes from Table 7.1 abs max (`环境温度`), and `source.csv` `ambient` is `-`.
Pin table 4.2 (p6) misprints `LO, 1LO2, LO3` for pads 9, 10, 11; Fig 4-1 (p5) and Fig 5-1 (p6) show pad 9=LO3, 10=LO2, 11=LO1.
In Table 7.1, `VS*` low (`VB-25V`) and `HO*` low (`VS-0.3V`) are not ground-referenced so `absolute` low is `-`; `nLIN*` abs max high is fixed `6V`, unlike `HIN*`/`LO*` (`VCC+0.3V`).
`VCC` is called `VDD` in Table 7.2 row 1 (4.5-20V) and p10 text (recommends 10-15V typ for HV MOS vs VCC 4.5-10V for LV MOS); `boot_operating` is not specified.
`supply_current` uses `IQcc` (0.1uA typ, 10uA max at VIN=0/5V, paired with `IQBS`); Table 7.2 also lists `Icc` max 300uA with inputs floating at VCC=12V.
`input_current` uses the highest pin-specific rows (`IHINH` 20/40uA max, `ILINL` 30/40uA max), which exceed generic `Iin(H)`/`Iin(L)` (15uA max); `IHINH`/`IHINL` rows misprint `VLIN` instead of `VHIN`.
`input_ohms`: `RIN` 240kΩ typ is labeled pull-down (`输入下拉电阻`), so applied to `HIN1/HIN2/HIN3` only; `nLIN*` pull-up ohms is `-`.
Table 7.2 lists `IO+` 1.2A typ (source) / `IO-` 1.4A typ (sink), whereas p10 text swaps them (1.2A sink / 1.4A source); `VOH` (0.7/1.0V) and `VOL` (0.3/0.45V) at 100mA are printed without ohms.
Fig 7-1 (p9) draws `LIN` without overbar and active-high, contradicting p4, Fig 4-1/table 4.2 (p5), Fig 5-1 (p6), and Fig 8-2 truth table (p11), which all show `nLIN` active-low.
