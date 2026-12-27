Source is Littelfuse 1812L Series datasheet (8 pp., no doc number, footer `Revised: GD. 06/10/24`, © 2024) from `rbtronic.com.ua` (`littelfuse.com` skipped; CERN mirror only had `01/10/23`).
`revision` is `-` because footer `Revised: GD. 06/10/24` gives initials and date rather than a revision code.
`trip_current` (`Itrip` = 1.95 A) is placed in `least` per p2 definition ("minimum current at which the device will trip in 20°C still air"); `hold` values (p3, note says "only for reference") are in `most` per p2 definition of `Ihold` ("maximum current device will pass without tripping").
Page 2 footnote defines `Rtyp` even though the table omits the `Rtyp` column; max device surface temperature in tripped state is 125C (p4).
`case.csv` `lead_length` uses `D` (0.3..1.2 mm, full bottom terminal width); `E` (0.15..0.65 mm) is the narrower strip to the castellation notch (p6).
`Pad Layout` (p6) prints only `land_inner` (3.45 mm), `land_length` (1.78 mm), and `land_width` (3.15 mm); `land_outer` and `land_centres` are omitted.
Marking discrepancy: p2 table prints `LF110•33`, while p6 drawing for 1.1A/33V shows two-line `LF 110 / -33`.
Page 7 Packaging table typos: `1812L75/24` and `1812L75/33` omit `0` in `Part Number` (Ordering Numbers have `0`); `1812L110/24` lists `Ihold Code` `1.10`; `1812L150ZR` uses code `Z` (2000 pcs) not in the diagram above.
`1812L110/33MR` is not AEC-Q200 (only note-2 parts `1812L075/24` and `1812L150/24` are); UL E183209, TUV R50119118 (p1, p2); MSL 1 (p4); p8 warns against rigid potting restricting expansion.
