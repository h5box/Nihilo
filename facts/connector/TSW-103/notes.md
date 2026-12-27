`samtec.com` is on the skip list; primary PDF is Samtec `F-219` (Rev `12NOV20`, `static.chipdip.ru`, 3 pp.; p.3 is a Mouser cover sheet); secondary `_b` is `TSW-XXX-XX-XXX-X-XX-XXX` Rev DJ (`datasheet.lcsc.com`, 6 pp., PDF ModDate 2012-05-16).
No `lands.csv`: neither document includes a recommended PCB land pattern for standard non-`-LL` `TSW-10x-07-G-S` headers (`F-219` p.2 prints 1.02 ± 0.03 mm hole only under `-LL` Locking Lead).
`amps` uses 4.3 A (mated with `SNT`, smallest in p.1 Current Rating table, 2 positions powered; `BCS` 4.6 A, `ESW`/`SLW`/`SSM` 5.2 A, `SSW` 5.7 A, `SSQ` 6.3 A).
`volts` uses 400 VAC (mated with `CES`, smallest for straight `-S`; `SSW` 550 VAC, `BCS`/`ESQ` 500 VAC; 450 VAC is `-RA/-RE` only).
`ambient` is -55 C to +125 C for `-G` gold plating (tin plating is -55 C to +105 C, p.1). `mates` lists `SSW` (first Board Mate series name; no full MPN printed).
`first` is `-` because the single-row `-S` body is symmetric with no contact-1 mark (`F-219` p.1 labels `01` on the right side of the diagram).
`case.csv` `body_along` uses the printed formula `2.54 x N` with `+0.38/-0.25` mm tolerance (B1/B2): 3 pos 7.37/7.62/8.00, 4 pos 9.91/10.16/10.54, 6 pos 14.99/15.24/15.62 mm.
`body_across` uses 2.54 mm (`.100`, left side of `F-219` p.1 `-S` view and B2 `.100 [2.54] REF`); `F-219` p.1 right side also prints `(2.48) .098` (discrepancy).
`height` is `-` because board-to-tip height is not printed directly (`leads_down` A = 2.54 mm, body height = 2.54 mm, post C = 5.84 ± 0.20 mm, total pin L/B = 10.92 mm, p.2/B5/B6).
`contact_ohms`, `withstand`, `cycles`, `ratings` (UL E111594 logo only, no rating table), and `packing` are not printed in either PDF; TSW is wave-solder only (not lead-free reflow).
