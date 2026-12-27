`HF115F/{005,012,024}-1ZS3` decodes per p3 as 1 Form C (`1Z`), plastic sealed (`S`), 5 mm pinning 1-pole 16 A (`3`), `AgCdO` (nil), Class B (nil). Only these 3 numbers are listed (p3 gives a builder key, no order-number table, and no packing qty).
No document number printed (catalog pp. 219–223, sockets pp. 103–104; footer `2025 Rev. 1.00`). p1–p5 extracted text is garbled; all values were read from rendered PNGs.
No DC resistive load rating is printed in any table: `amps` and `switch_dc` are `-`. p1 gives `Contact rating (Res. load): 16A 250VAC` (`switch_ac`) and `Max. switching current: 16A` (unspecified AC/DC); p5 curve drops sharply above ~22 V DC (~2.5–3 A at 30 V).
`ambient` is `-40C..85C` (p1 Characteristics); VDE p2 rates `1Z(S)3` `AgCdO` `16A 250VAC` at `70°C` (UL/CUL lists `16A 277VAC`).
`coil_ohms` lists nominal 23 °C values (`62`/`360`/`1440` Ω); p1 prints `x (1±10%)`, not computed as min/max.
`coil_most` is `-`: p1 `Max. Voltage` (`7.5`/`18`/`36` V) is short-period only per Note 2. p5 curve ends at `1.4xUn` at `85°C`/`16A`.
`load_least` is `-` (p3 Note 3 `10mA 5VDC` is for gold-plated `G` types only). `cycles_loaded` is `-` (p1 `1x10^5` ops is specified for `1H3B` `AgNi`, not `1ZS3` `AgCdO`).
No pin numbers on the relay (p3/p4): pads 1–8 are numbered CCW from upper-left seen from above (`y`-mirrored from p4 bottom view; `1Z3` is symmetric across rows). Order `COIL`→`NC`→`COM`→`NO` matches p3 wiring and p6/p7 sockets.
`lands.csv` shows holes and drill `1.3` mm only (no pad copper diameters); grid is `2.52` mm (`5.04` mm contact pitch, `7.56` mm row span, `20.16` mm coil-to-COM).
`case.csv` `lead_width` is `-`: coil pins are `0.5x0.5` mm, contact pins `0.5x0.8` mm (p3 label says `(3 terminals)` even for 6-terminal `1Z3`). `leads_down` is `3.6±0.5` mm from seating tab bottom.
