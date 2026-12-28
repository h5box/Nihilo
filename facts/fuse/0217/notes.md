Source is the 4-page Littelfuse 217 Series datasheet (footer prints `Revised: GD. 02/09/21`, Arrow.com watermark) from static.chipdip.ru; a newer 07/14/23 revision exists on Mouser but Mouser aborted the connection.
No full `.MXP` order numbers are printed in the PDF; all three listed numbers are assembled from the p. 4 key (`0217` + amp code + `MX` + blank cartridge option + `P`; dot between whole amp code and `MXP`). PDF says Bulk 1000 pcs/pkg (`MX`, p. 3/4); `source.csv` `packing` is `-` since `forms.md` has no `bulk` token and box vs. bag is unstated.
`limits.csv` `volts`: p. 2 `Voltage Rating (V)` prints `250` for all ratings (AC, `volts_ac=250V`); `Interrupting Rating` gives DC ratings for 5 A (`70A@60VDC`) and 2 A (`70A@60VDC`, `70A@75VDC`), recorded as `60V` and `75V` respectively. For 8 A only `80A @ 250VAC` is given, so `volts` falls back to AC `250V`.
`drop` in `values.csv` comes from `Maximum Voltage Drop at Rated Current (mV)` (p. 2) and is placed in `most`.
`Maximum Power Dissipation At 1.5In (W)` (not in form, p. 2): 2.5 W (5 A), 1.6 W (2 A), 4 W (8 A).
Opening times (p. 1) differ between `0.125A-6.3A` (2 A, 5 A) and `8A-15A` (8 A) at 150%, 400%, and 1000% load.
Page 3 Temperature Re-rating Curve (visual read): ~110% at -55C, ~104% at 0C, ~101% at 25C, ~97% at 60C, ~93% at 100C, ~91% at 125C.
`case.csv` uses the cartridge drawing `0217 000P` (p. 4): 20±0.5 mm length, Ø5.2 +0.1/-0.2 mm diameter, 5.1±0.6 mm end-cap length; no PCB land pattern (uses fuse holder/block/clip). Axial-leaded (`XEP`) drawings on p. 4 are not used.
Minor typos in PDF: `0.1 sec.. Max.` (p. 1, 0.032A-0.100A at 400%) and `cartidge` (p. 2 footnote).
Agency note: for 8 A (`0217008.MXP`), VDE approval applies to cartridge versions only (p. 2 `*`), and it lacks CCC/CSA/SEMKO/BSI approvals (p. 2).
