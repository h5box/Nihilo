# SMAJ
- Genuine Littelfuse `SMAJ Series` datasheet (revised 11/20/15, no document number printed), downloaded via LCSC `C148213`.
- All 108 `SMAJ*A` / `SMAJ*CA` order numbers from p. 2 are listed in `source.csv` (DO-214AC / SMA, reel 5000 per p. 6). `ambient` is `-` because p. 1 only specifies `TJ = -65..150 C` (storage `-65..175 C`).
- `watts` is `-` per `forms.md` because `PD = 3.3 W` (p. 1) is specified on an infinite heat sink at `TL = 50 C`. `RθJA = 120 C/W` (5.0x5.0 mm copper pads), `RθJL = 30 C/W` (p. 1).
- `IFSM = 60 A` (8.3 ms single half sine wave, unidirectional only, p. 1). Note 5 (p. 1): stacked-die parts are rated 600 W (`VF < 5.0 V` at 25 A) vs 400 W (`VF < 3.5 V` at 25 A) for single-die; `values.csv` records 400 W / 3.5 V.
- ESD (p. 1): IEC 61000-4-2 `30 kV` contact and `30 kV` air. Notice p. 2 footnote: for bidirectional types with `VR <= 10 V`, the `IR` limit is doubled (does not affect `SMAJ24CA`).
- `capacitance_curve` is read off the dashed `Uni/Bi-directional V=VR` line in Fig. 5 (p. 4) at each part's midpoint `VBR`: ~400 pF (14.0 V), ~190 pF (28.1 V), ~77 pF (67.8 V).
- `case.csv` (`DO-214AC` / SMA, p. 5): `F` standoff max 0.203 mm, `H` lead thickness 0.152..0.305 mm; `land_inner` (`K`) is max 2.300 mm, `land_length` (`J`/`L`) is min 2.100 mm, `land_width` (`I`) is min 1.800 mm.
