Source: ECS Inc. International `ecx-31b.pdf` (`Rev.2022` at bottom right of p. 1, no document number or separate date; `document` and `date` left `-`).
Only `ECS-.327-12.5-34B-TR` is printed in full (as the p. 1 Part Numbering Guide example); other CL/tolerance/packing combinations are fragments in a key and omitted per `forms.md` §2.
`pins.csv`: p. 1 labels pad 1 `In/Out` and pad 2 `Out/In`, mapped to `X1` and `X2` (`passive`) per `forms.md` §10.
`tolerance` (`± 20 *` ppm, @ +25°C) is entered symmetrically as `-20..20` ppm; `aging` (`±3` ppm, First Year, @ +25°C ±3°C) is printed in the MAX column and entered as `most` `3` ppm (`-,-,3`) per `forms.md` §1 rule 4 (strip `±` before non-tolerance/accuracy numbers).
`parabola`: printed as `Temperature Coefficient` MIN `-0.028`, TYP `-0.034`, MAX `-0.040` in `ppm/°C²`; unit written `ppm` per `forms.md` §10 (no `ppm/C2` unit in §1). Ordered `-0.040, -0.034, -0.028` (keeping printed signs) because `facts.py check` rejects `-0.028` to `-0.040` as not rising from `least` to `most`.
`esr`: printed as `70K Ω` max, written `70` `kohm`.
`case.csv`: 2-pad end-to-end SMD package (`across` = 3.2 mm, `along` = 1.5 mm). Bottom view prints `(2.4)` mm pad center-to-center (across), `1.8` mm inner gap, and `0.1` mm edge insets; `pitch` left `-` (single pad per side).
Suggested land pattern (p. 1 Fig. 2) prints `1.1`, `1.4`, `1.1`, and `1.9` mm without tolerances; `land_centres` and `land_outer` left `-` rather than computed.
Note `*Contact ECS for availability` refers to `± 20 *` / `* C = ± 10 ppm`; `ECX-31B` p. 1 also lists Storage Temp `-55..+125 °C` and Insulation Resistance `500M Ω @ 100V DC`.
