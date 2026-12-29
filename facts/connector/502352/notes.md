Primary PDF (6 pp) combines Molex SD-502352-001 Rev K1 (2017/12/06, pp. 1-4) and SD-502352-002 Rev J (2016/03/08, pp. 5-6, embossed tape package, 700 pcs/reel, 24 mm tape); p. 1 Note 4 points to SD-502352-002.
Secondary doc is Molex PS-502351-001 Rev T2 (2024/09/26, 12 pp), read online via official URL; direct binary fetch from molex.com timed out, so `sha256_b` is `-`.
`amps`: PS-502351-001 §3 (p. B2) gives 3.0A (AWG#22), 2.0A (#24), 1.5A (#26), 1.0A (#28), 0.5A (#30); smallest (0.5A) recorded per forms.md. Max insulation OD is 1.4 mm.
`ambient`: -40C to +105C incl. temperature rise when mated with standard 502351 (PS-502351-001 p. B2); Molex part sheets/brochure note -40C to +125C with ISL 560123 or TPA 505151.
`contact_ohms`: initial dry-circuit max is 10 mohm (PS-502351-001 §4-1-1, p. B3), rising to 20 mohm max after 30 cycles or environmental tests. No per-standard current rating is printed (`ratings` = `-`).
`source.csv` omits gold-plated variants 502352-0210/0410 (plating-only difference from 0200/0400) and non-hyphenates order numbers to match list.csv; SD-502352-001 prints hyphens (`502352-0200`).
`mates`: SD-502352-001 Note 3 / PS-502351-001 §2 list `502351-**00` (natural, first listed); circuit-specific 502351-0200/0400 are confirmed in Molex brochure 987650-8742 Rev. 1 (p. 3).
`crimp`: first listed tin terminal is `50212-8*00` (AWG 24-30); SD Note 3 also lists `50372-8*00`, `560085-0101` (AWG 22-26), and gold `56161-8*81`.
`first` is `-`: SD-502352-001 does not mark pin 1 (top view shows trademark `M□□` left, cavity/die `1A` right). `mated_height` is `-` (wire-to-board; mated depth `(11)` mm on p. 1, header height 6.4 mm).
`lands.csv` (component side, opening down, p. 1): signal pads 1.2x3.2 mm at 2 mm pitch (`y=0`), nail pads 1.7x5.3 mm at `2N+1.4` mm inner gap (`x=±3.55` for 2R, `±5.55` for 4R) and `y=-5.48` mm from overall 9.73 mm span; all ±0.05 mm.
