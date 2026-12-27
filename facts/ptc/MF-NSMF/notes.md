Datasheet lists 34 models without the `-2` tape-and-reel suffix (shown only in the How to Order key, p. 7); non-listed models in `source.csv` are kept as printed rather than appending `-2`.
`MF-NSMF050-2` and `MF-NSMF110-2` are Style 1 (1206) with different heights `C`, entered as `1206-S1-0.85` and `1206-S1-0.70`; Style 2 models share the same recommended pad layout (p. 8).
Packaging Quantity table (p. 7) prints `MF-NSMF025/30` (missing trailing `X`) and `MF-NSMF075X/16X` (extra `X`, also in Typical Part Marking, p. 7) vs `MF-NSMF025/30X` and `MF-NSMF075/16X` on pp. 1, 3, 6, 8-9, 12.
`R1max` (`ohms_after`) is measured 1 hour post reflow (pp. 1-2); electrical ratings and derating are specified at 23 C (within 20-25 C).
`Itrip` and derated `hold` currents have no min/typ/max column label, so they are entered in `typical`; `MF-NSMF110` derated hold at 60 C is printed as 0.80 A (vs 0.83 A at 50 C and 0.65 A at 70 C).
Shared `all` rows (`peak-amps` 100 A, `trip_time` 0.10 s at `itest=8.0A`, `tripped_power` 0.6 W) cite p. 1 (`MF-NSMF050`); matching values for `MF-NSMF110` are on p. 2.
Style 1 terminals span body width `B` with un-dimensioned notches, so `lead_width` is `-`; `land_centres` and `land_outer` are not printed and left as `-`.
Hand soldering is not recommended (p. 10); Pb-free reflow peak temperature is 260 C. Application notice (p. 13) requires thermal expansion clearance under fault conditions.
No document number is printed; `revision` `AC` and `date` `11/23` are from the series footer on p. 12 (pp. 13-14 carry notices `MFAN 12/18` and `C1753 05/17/18R`).
