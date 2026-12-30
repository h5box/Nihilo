Edition: Product version 06, Document revision 00, dated 2020-01-16; page footers (pp. 2-23) print `REF 1803578`.
`1803578` appears only in the footer as `REF 1803578`, not as an orderable product entry; this sheet covers `1803581` (`MC 1,5/ 3-ST-3,81`, 3-pos), so `1803578` has `-` in `source.csv`.
Packing: pp. 1 and 8 say "packed in cardboard" with 250 pieces per package (p. 8 and p. 19), entered as `box 250`.
No `lands.csv`: `1803581` is a cable-mounted female plug with no PCB pins or recommended land pattern (p. 4 line "Solder pins per potential: 1" appears to be a template artifact).
`facing`: entered `side` per `Connection direction: 0 °` (p. 1) and `Connection direction of the conductor to the PCB: 0 °` (p. 4), though as a cable plug it mates with both horizontal (`MC`) and vertical (`MCV`) headers (pp. 19-23).
`first`: p. 7 (first-angle projection, drawing `00850524 /02`) labels `position 1` on the left when looking into the wire entry face (and left in the top view with wire entry down); rotated 180° so the mating opening points down, `position 1` is `right`.
`case.csv`: tolerances taken from the p. 7 drawing (`pitch` `3.81 ± 0.1`, `body_along` `dim. w` pos. 3 `12.22 ± 0.15`, `height` `11.1 ± 0.15`); `16.1` (overall) and `9.5` (rear housing block) are basic framed dimensions without tolerance.
`ambient`: `-40C..100C` is dependent on the derating curve (p. 8). `wire`: section 5.4 gives `28 ... 16 AWG` (metric 0.14-1.5 mm2 in 5.3); cULus (p. 18) rates `30 - 14 AWG`, and CSA/cULus Usegroups B and D are both `300 V / 8 A`.
`withstand`: `1.39 kV` is the power-frequency withstand voltage `(50/60 Hz)` in combination tests (pp. 21-23); test duration is not stated.
