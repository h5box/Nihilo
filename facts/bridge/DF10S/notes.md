DF005S is listed as discontinued on p.4 (still printed in full, so included in `source.csv`). No operating ambient range is printed (`-`).
`limits.csv` `volts` uses `part` column (`DF10S` 1000 V, `DF06S` 600 V); `values.csv` uses `part` column for `reverse` (`vr=1000V` vs `vr=600V`).
`theta-ja`: p.2 prints `62 C/W` (single-die, Note 1, 13x13 mm — taken as first printed), `50 C/W` (multi-die, Note 2, 13x13 mm, unusually lower than single-die), and `105 C/W` (multi-die, Note 2, 1.3x1.5 mm). Note 1 calls 13x13 mm "Minimum Pads"; Note 2 has typo "tow dices".
`forward` `typical` is `-`: EC table p.2 gives only max `1.1 V` at `IF=1.5A`; p.1 features list gives typical `0.94 V` (table wins per rule 3).
`reverse` on p.2 specifies `TA = 25C` and `TA = 125C`, recorded under `tj=` to satisfy `each vr tj`.
`I2t` fusing line on p.2 says `t < 8.35 ms` while `IFSM` says `8.3 ms` (`surge_time = 8.3 ms`). `recovery` is not printed.
`case.csv` `height` `2.20..2.60 mm` (p.5 side view) is plastic body height only, excluding `0.076..0.330 mm` lead standoff (overall seated height not printed). `7.370..7.874 mm` is lead-shoulder width; `(1.12)` is body-edge-to-lead offset.
`land_centres` and `land_inner` are not printed; `land_pitch` `(5.10)`, `land_length` `(1.50)`, and `land_width` `(1.30)` are reference dimensions in parentheses.
