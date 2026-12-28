Genuine EVISUN Chinese datasheet (`B_S-1WR3 系列`, rev V1.0); no doc number or date printed on pages (PDF metadata title `B_S-1WR3 系列_V1.0_20210902.cdr`, created 2023-07-10).
Datasheet covers 3.3/5/12/15/24 V input models; `source.csv` lists only the 5 V input group per `forms.md`.
`limits.csv` `absolute` is `-`: p. 2 prints only input surge voltage (`输入冲击电压`) `-0.7` to `9 Vdc` for 5 V input, with no duration stated.
Operating range is `-40°C..+105°C` (p. 1, 3), derating linearly from `100%` at `85°C` to `80%` at `105°C` then dropping to `0%` (Fig. 2, p. 4); `ambient` records `-40C..85C`.
Isolation withstand is `1500 VDC` for 1 min (<1 mA) and `3000 VDC` for 1 s (<1 mA) on p. 3; `isolation` records the 1-min rating.
Error envelope (Fig. 1, p. 3, `其它输出`) is `-7.5%/-2.5%/+2.5%` at 100% load and `0%/+5%/+10%` at 10% load; p. 5 advises a 5-10% dummy load if actual load <10%.
Pin table (p. 4) names pins `-Vin/+Vin/-Vout/+Vout`; Fig. 3 schematic (p. 4) labels them `GND/+Vin/0V/+Vo`. Recommended PCB layout (p. 4) specifies `Ø1.0 mm` holes on a `2.54x2.54 mm` grid with no copper pad size.
Lead thickness across body is `0.3±0.10 mm` (`端子截面公差: ±0.10 mm`, p. 4); pin 1 to end `2.03±0.50 mm`, pin 1-4 span `7.62 mm`, row offset `0.9 mm`, skirt lip `0.5 mm`. General tolerance `±0.25 mm` applied in `case.csv`.
Typical filter caps (Table 1, p. 4): `Cin=4.7uF/16V`, `Cout=10uF/16V`. ESD immunity (p. 3): IEC/EN61000-4-2 Air ±8 kV, Contact ±4 kV (Criteria B).
