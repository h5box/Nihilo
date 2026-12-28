Commercial composite shielded inductors (`IHLP-4040DZ-01`, Vishay Dale, doc 34193, rev 02-Oct-2026); both target parts use `ER` packing (500 pcs on 13-inch reel, p2).
Page 2 shows only a global part number key (no full orderable part numbers printed); per `forms.md`, only the two target numbers are entered in `source.csv`.
Misprint on p2 Global Part Number key: example code `6R8` is printed as `6R8 = 2.0 uH`, whereas Description at top of p2 correctly says `6.8 uH`.
Page 1 has two dimension/pad diagrams: `case.csv` uses the left diagram (`1.0 uH and above`, covering both 10 uH and 4.7 uH). Values `0.56 uH and below` use wider terminals (`4.7 +- 0.3 mm`) and pad layout (`outer 12.192 mm`, `inner 5.842 mm`, `width 4.953 mm`).
`land_length` is `-` because the pad layout prints only outer (`12.065 mm`), inner (`5.817 mm`), and pad width (`3.251 mm`). All linear dimensions are in inches `[millimeters]`; bracketed mm values entered.
Total part temperature (ambient + temperature rise) must not exceed 125C under worst-case operating conditions (p1 Notes).
`resonance` (SRF) is `-`: p1 Features mentions only `Frequency range up to 5.0 MHz`, not self-resonant frequency.
Optional polarity marking (`EP` package code, 1000 pcs reel) identifies the start/inside winding lead (p2-3); `ER` code does not include polarity marking. `EK`/`EP` 1000-piece reels involve a tape pitch change (p2).
