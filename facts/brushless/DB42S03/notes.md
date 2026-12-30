Edition verified: DWG.NO DB42S03, rev 4, date 24.10.14 (1 page); triangle 2/3/4 mark revisions in the history table, triangle 1 is from an earlier rev not shown.
`diameter` and `case.csv` `body_across`/`body_along`: motor frame is square (`□42±0.3` mm, chamfered corners), not circular; `∅22` (+0/-0.025) is the front centering boss (3 mm tall).
`length` / `height`: body length is `41±1` mm; dual shaft `∅5` (+0/-0.013) extends `24±1` mm front (from body face, incl. 3 mm boss) and `13.5±1` mm rear.
Mounting holes: front `4-M3x0.5` depth 4.5 min on `□31±0.2`; rear `2-M2.5` depth 2 min at `19.05` mm. General tol: X ±0.5, 1PL ±0.2, 2PL ±0.1, angle ±30'.
`resistance` (1.5±15% ohm @25C) and `inductance` (2.1±20% mH @1kHz) are phase-to-phase on a delta winding; percentage tolerances are not computed into min/max.
`pole_pairs`: half of printed 8 poles (`8/3` pol./phase; Hall 24 impl./rev). `rated_current` (1.79 A) has no rms/peak/supply qualifier printed.
`pins.csv`: 8 flying leads (`L=400±20` mm; motor UL1430 AWG20: YEL=U, RED=V, BLK=W; Hall UL1430 AWG26: RED=+5V, BLU=H1, WHT=H2, GRN=H3, BLK=GND); Hall output type (open-drain vs push-pull) is not specified, so marked `output`.
`step`: `facts.py` allows one row because `forms.md` writes `halls` without `each`; row 1 (col 1) is `halls=001`->`VW`. Full table (`Dir. <->`, H1H2H3): `001`->VW, `011`->UW, `010`->UV, `110`->WV, `100`->WU, `101`->VU.
Other specs not in form: rated power 26 W, temp rise max 80C, insulation class B 130C, insulation 100 Mohm, dielectric 500 VAC 1 min, humidity max 85% non-condensing, Fa=10 N, Fr=28 N at a=20 mm, axial/radial play 0.08/0.02 mm at 4.5 N.
