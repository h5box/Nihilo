Source is original TDK datasheet (footer `20171019 / cmf_automotive_signal_act1210l-201_en`, dated `October 2017`, 8 pages) fetched from `rxelectronics.com` (`robots.txt` allows `/`); `product.tdk.com` returned HTTP 403, `farnell.com` and `selstorage.ru` timed out, `tme.eu` returned Cloudflare 403.
`ACT1210L-201-2P-TL00` is also cross-referenced under TDK Electronics/EPCOS code `B82786L0204N002` in external distributors (not printed in this 2017 datasheet).
Winding 1 connects pads 1–4 (`1A`–`1B`), winding 2 connects pads 2–3 (`2A`–`2B`), marked `No polarity` (p. 5).
`inductance` is `200 uH` at `100 kHz` with printed tolerance `+30/-10%` (180..260 uH implied; not computed per rule 1.1).
`impedance` is left `-` because `choke` does not mark it `curve`; p. 7 plot shows common-mode impedance approx. `1.15 kΩ` @ 1 MHz, `9.4 kΩ` @ 10 MHz, peak `~26 kΩ` @ 35–40 MHz, `~11.7 kΩ` @ 100 MHz, `1.15 kΩ` @ 1 GHz.
`limits.csv` `amps` is `70 mA` flat up to ~115 °C and derates linearly to `50 mA` at 125 °C (p. 6 derating plot). `Insulation resistance` is `10 MΩ min.` (p. 6); dielectric `withstand` voltage and `-3 dB cutoff` are not specified (`-`).
`case.csv`: `body_across` `3.2±0.2 mm` spans the terminal outer edges (excl. side weld bosses; `span` `3.9 mm max.` includes bosses); `body_along` is `2.5±0.2 mm`, `height` `2.5 mm max.`.
`pitch` is not printed (`-`); end view prints foot width `0.6 mm` (to outer bend) and inner gap `0.5 mm` (`~1.1 mm` implied), coplanarity `0.1 CZ` (4x).
Land pattern (p. 5) prints only `land_outer` `4.1 mm`, `land_inner` `2.0 mm`, row total `1.6 mm`, and row gap `0.4 mm` (`land_length` 1.05, `land_width` 0.6, `land_pitch` 1.0, `land_centres` 3.05 implied; left `-` per §6).
AEC-Q200 compliant, RoHS/halogen-free, individual weight `0.075 g`, `TL` reel (`Ø330 mm`) `6,000 pcs/reel` (p. 3/8).
