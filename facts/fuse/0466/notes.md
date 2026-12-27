Source is Littelfuse 466 Series datasheet (3 pp., no doc number, footer `Revised: GD. 06/21/23`, © 2023) from `static.chipdip.ru` (`littelfuse.com` skipped).
`0466.125NRHF` is included in `source.csv` because p3 prints it in full in the Example; other ratings are formed from the Amp Code key and omitted.
On p1, footnotes 1 (`Measured at 10% of rated current, 25°C.`) and 2 (`Measured at rated voltage.`) lack superscript markers in the Electrical Specifications table; footnote 1 applies to cold resistance, while footnote 2's column is unmarked.
Both AC and DC voltage ratings match `Max Voltage Rating` (63 VAC/VDC for `0466002.NRHF`, 32 VAC/VDC for `0466005.NRHF`); `breaking` lists `50 A` for each (`Vac` and `Vdc`).
Nominal power dissipation on p1 (not in `fuse` form): 0.1575 W (`0466002.NRHF`), 0.3688 W (`0466005.NRHF`); marking codes (p3): `N` (2 A), `T` (5 A).
Agency approvals (p1): `0466002.NRHF` has CE, UKCA, TUV, UR, CSA; `0466005.NRHF` has TUV, UR, CSA only (no CE or UKCA).
Re-rating note on p2: temperature re-rating curve is in addition to the standard 25% re-rating for continuous operation (example at 70C: 0.75 * 0.80 = 0.60 of rated current).
`case.csv` `lead_length` uses bottom termination `0.559 ± 0.127 mm` (top wrap-around is `0.660 ± 0.127 mm`); `land_*` uses `REFLOW SOLDER` on p3 (`WAVE SOLDER`: outer 4.83, inner 1.52, length 1.65, width 2.03 mm).
`NR` = 5000 pcs on 8 mm tape and reel; `HF` = halogen-free; p3 notes insulation resistance >10,000 ohms after opening.
