littelfuse.com returned HTTP 403 on robots.txt, so this reading uses the LCSC distributor copy of the Littelfuse 5.0SMDJ Series datasheet (Revised: GD.09/18/23, 6 pages, no document number).
Steady dissipation `watts` is `-` because p. 1 specifies `PD = 6.5 W` only on an infinite heat sink at `TL = 50 C`, not at 25 C ambient.
IEC 61000-4-2 ESD rating (`30 kV` air and `30 kV` contact) is taken from Features & Benefits (p. 1); no HBM rating is listed (`esd-hbm` is `-`).
`PPPM = 5000 W` (10/1000 us, `TL = 25 C`, `8.0 x 8.0 mm` copper pad area per terminal, Note 2) is entered under `pulse_power` (`most`); Note 1 also specifies derating above `TJ (initial) = 25 C` per Fig. 3.
`RthetaJL = 15 C/W` (typical) and `IFSM = 300 A` (8.3 ms half sine wave, unidirectional only) are on p. 1; `VF = 5.0 V` max at `100 A` is unidirectional only.
Figure 5 (p. 4) plots `Cj` vs `VBR` (not `VR`); `capacitance_curve` values are read off the `Uni/Bi-directional V=VR` dashed curve at midpoint `VBR` (`28.1 V` -> `~2000 pF`, `67.8 V` -> `~610 pF`, `56.1 V` -> `~790 pF`).
Table header on p. 2 spells "Maximun Clamping Voltage" and prints `5.0SMDJ140A` `VC = 226.1 V` (others end in `.0`); `5.0SMDJ180A` to `440A` omit decimal `.0` in `VR`/`VBR` and have no UL approval (`-`).
All 90 order numbers printed in full on p. 2 (45 unidirectional `A` + 45 bidirectional `CA`) are listed in `source.csv` with `reel 3000` (standard `5.0SMDJxxxXX`, p. 6; `-T7` reel 500 is only a key pattern).
No-`A` suffix parts (10% VBR tolerance, 5% higher VC) are mentioned only in the p. 2 footnote and are not printed in full, so omitted from `source.csv`.
