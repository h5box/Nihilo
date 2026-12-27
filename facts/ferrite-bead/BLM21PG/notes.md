Source is Murata Spec. No. JENF243A-0005AA-01 (10 pp., no date printed; PDF metadata CreationDate 2020-10-26), downloaded from RS Online because pim.murata.com returned HTTP 403. It is newer than LCSC's 2018 JENF243A-0005Y-01.
`revision` is `AA-01` (suffix of `JENF243A-0005AA-01`). `impedance_ghz` is `-` because the document has no 1 GHz impedance table or curve.
DC resistance uses `Initial Values` (`0.045` ohm for BLM21PG221SN1D, `0.02` ohm for BLM21PG600SN1D); `Values After Testing` are `0.09` ohm and `0.04` ohm (p.1).
Rated current for BLM21PG, BLM21SN, and BLM21SP (`*1`) derates linearly above 85 C to the 125 C value (`amps_hot`, p.1, p.3). BLM21RK, BLM21BB, BLM21BD, and BLM21AG list a single un-derated current.
BLM21PG300SN1D/B lists `20 min.` impedance (typ 30 ohm) and BLM21SN300SN1D/B lists `30±10Ω` instead of `±25%` (p.1); BLM21BB151SZ1D/B uses `SZ1` rather than `SN1` (p.2).
Excluded 4 printed parts with a different case (T=1.25±0.2 mm, 0.014 g, plastic tape 3000/reel): BLM21BD222SN1L, BLM21BD222SN1B, BLM21BD272SN1L, BLM21BD272SN1B (last two also E=0.3±0.2 mm, p.3, p.5-6). BLM21BD222TN1D/B share 0805 and are included.
Bulk (`B`) packaging has no quantity printed, so `packing` is `-` (`D` paper tape is `reel 4000`, p.6). Unit mass is 0.010 g typ and there is no chip marking (p.3).
`case.csv` uses `0805` (2012 metric) and Reflow land pattern (`a=1.2`, `b=2.4`, `c=1.25` mm, p.7); Flow is `a=1.1`, `b=3.5`, `c=0.95` mm. For BLM21PG copper width `d` is `1.25` mm for 2 A (all Cu) and 3-4 A (35/70 um Cu), `2.4` mm for 3-4 A at 18 um Cu (p.7).
`source.csv` `differs` omits `amps_hot` (PG/SN/SP high-temp derating of `amps`) and non-`%` tolerances (PG300 `20 min.`, SN300 `±10Ω`).
