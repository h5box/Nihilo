Source PDF is EVISUN (兴宁市易成电子科技有限公司) B_S-1WR3 V1.0 (5 datasheet pages labeled 共5页; file has 6 pages because p. 6 is an appended X-ON Electronics link sheet; no issue date printed, PDF CreationDate 2024-07-25).
limits.csv absolute for +Vin is -: p. 2 prints 输入冲击电压 (input surge voltage) -0.7..18 Vdc for 12 V modules, which is a surge rating rather than a continuous absolute maximum.
limits.csv ambient is -40C..85C (full-power range without derating); p. 3/p. 4 allow operation to +105C with linear derating from 100% at 85C to 80% at 105C, dropping vertically to 0 at 105C.
values.csv frequency: p. 3 prints 200-340 KHz inside the TYP column; entered as least=200, most=340. drift: p. 2 prints ±0.02 %/°C in TYP column (± omitted per rule).
values.csv isolation: 1500 VDC for 1 min (<1 mA) entered; p. 3 also prints 3000 VDC for 1 s (<1 mA).
p. 1 headline claims no-load input current as low as 6 mA, while p. 2 table gives 4 mA typ / 7 mA max for 12 V input; table value used. p. 1 table header prints (MA) instead of mA.
p. 4 drawing: general tolerance ±0.25 mm, terminal cross-section tolerance ±0.10 mm (lead section 0.50×0.3 mm), pin 1–4 span 7.62 mm, edge to pin 1 2.03±0.50 mm, corner step 0.5 mm, pin center to back edge 0.9 mm; PCB layout gives hole Ø1.0 mm on a 2.54×2.54 mm grid (no copper pad diameter printed).
p. 4 pin table names pins -Vin, +Vin, -Vout, +Vout; p. 4/5 schematics label them GND, +Vin, 0V, +Vo. Recommended bypass caps (p. 4 Table 1): Cin 2.2uF/25V, Cout 2.2uF/25V.
source.csv lists all 6 full 12 V-input order numbers from p. 1 (B1212S-1WR3 first, then B1203S/B1205S/B1209S/B1215S/B1224S-1WR3); p. 5 EMC Table 2 mentions C4 not shown in Fig. 4.
