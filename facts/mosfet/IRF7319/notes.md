Genuine International Rectifier datasheet PD - 9.1606A (9/15/97, PRELIMINARY), downloaded from distributor DeviceMart (devicemart.co.kr); IR was later acquired by Infineon.
The newer PbF sheet (PD - 95267, 8/17/04) was only found on blocked/403/verify-gated hosts (infineon.com, easyiee.com, pdf.icgoo.net). This 1997 sheet prints IRF7319 without the TRPBF suffix and omits reel quantity (packing=-).
ambient in source.csv is - because no order-number table or recommended operating conditions table exists; p.1 gives only absolute-max TJ, TSTG (-55 to +150 C).
amps (ID), watts (PD), and theta-ja (RθJA) carry note 5: surface mounted on FR-4 board, t <= 10sec; no steady-state table values are given.
P-channel voltages and currents are written without minus signs per forms.md 1.9 (e.g. VDS -30 V -> 30V, ID -4.9 A -> 4.9A, VGS(th) -1.0 V -> 1.0V, VSD -0.78/-1.0 V -> 0.78/1.0V).
Misprints in PDF: p.2 VSD cites note 3 (avalanche test) instead of note 4 (pulse width); p.9 SO-8 table prints L min in inches as 0.16 (for .016, mm is 0.41..1.27) and note 5 writes 0.25 (.006) (0.25 mm is .010 in).
gate_diode is no: p.1 schematic shows only drain-source body diodes, with no gate protection diode shown or named.
land_centres and land_inner are -: p.9 recommended footprint prints only land_outer (6.46 mm), land_length (1.78 mm), land_width (0.72 mm), and land_pitch (1.27 mm).
