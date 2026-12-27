`bourns.com` skipped per README; used official Bourns PDF (`REV. 01/20`, 3 pages) mirrored on LCSC (`C780213`). No document number is printed for the datasheet (`C1753 05/17/18R` on p3 is the legal disclaimer ID).
All 16 full part numbers from p1 table included in `source.csv`: `SRN6045-100M` and `SRN6045-220M` first, then the remaining 14 (`1R0Y`..`8R2Y` with `tolerance=30%`, `150M`..`221M` with 20%).
`tolerance`: p1 table prints `Tol. %` as `20` without `±`; written `-20..20 %` per forms.md Rule 4.
`ambient`: `-40C..125C` includes self-heating temperature rise (p1 General Specifications).
`case.csv`: bottom terminal gap is `2.5 mm REF` (not `lead_length`); terminal length/width are not printed separately. `land_outer` (6.3 mm) and `land_centres` (4.3 mm) are not printed, so left `-`.
Inductance tested at `100 kHz / 1 V`; Q (`17` ref) tested at `2.52 MHz` for both `100M` and `220M`.
Semi-shielded construction (`shield=half`): ferrite core with magnetic epoxy resin coating.
