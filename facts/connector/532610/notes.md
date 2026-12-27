Main doc `PS-51021-024` rev N (2012/03/09, docs.rs-online.com); drawing `_b` `532610001-SD` rev C (2022/06/03, tvsat.com.pl). `molex.com` skipped.
Other circuit counts (3, 5-15, 17) omitted from `source.csv` (different cases); added `532610427` (4-ckt black, B1). Reel qty is 1000 (B3 note 9).
Operating temp is `-40C..85C` incl. terminal temp rise (`PS-51021-024` p2); Molex's 2020 product sheet for `0532610471` lists `-40C..105C`.
`amps=0.8A` is the smallest rated current across wire gauges (1.0A for AWG 26-30, 0.8A for AWG 32; `PS-51021-024` p2).
`first=left`: `532610001-SD` B1/B2 label `CIRCUIT 1` on the right when opening points up -> left when rotated so opening points down (§10).
`mates` gives `51021-0200`/`51021-0400` from `51021-**00` (p1, B5); `crimp` is first listed `50079-8*00` (AWG 26-28; also `50058-8*00` for AWG 28-32).
`ratings` is `-` (no UL/IEC/VDE rating table in `PS-51021-024`; UL 498 cited only for temp rise test, 30C max rise p5). Wire-to-board mated height `(3.4)mm` (B2/B6; `mated_height=-`).
Typo in `532610001-SD` B2 PCB layout: prints `A ±0.1` for `(N-1)x1.25` pitch span (from old `SD-53261-024`), which is column `B` in the B1/B2 table (1.25/3.75mm).
`lands.csv` (B2, rotated 180° so opening faces `-y` and pin 1 is left `-x`): `y=0` at signal pad centers, `M1`/`M2` at `y=-2.9` (0.8+0.6+1.5), `x=±(B/2+3.6-1.05)`.
`lead_length=0.4mm` is the flat foot contacting datum V (B1 section W-W; tail protrudes `1.0±0.4mm` past housing). Main cavity `D=4.25/6.75`, full plastic housing incl. ears `C=7.25/9.75` (`body_along`), over metal nails `A=7.65/10.15±0.4mm`; nails `1.48` flat, `1.7±0.3` X, `(2.2)` Y (`tab_*=-`).
