Image-based PDF (0 embedded text), authentic Infineon Final Data Sheet Rev. 2.3 (2016-09-23, 11 pp., no document ID), from `datasheet.lcsc.com` (`C536479`).
p. 1 prints `IPB017N10N5` without the `ATMA1` packing suffix; packing method/qty and ambient temperature range are absent (`Tj, Tstg` is -55..175 C).
`pins.csv` has 7 pads (`1`=`G`, `2/3/5/6/7`=`S`, `EP`=`D` tab/pin 4); pin 4 is the cropped stub tied to the drain tab, and p. 10 `FOOTPRINT` has 6 finger pads (`N=6`) plus 1 tab pad.
`limits.csv` `volts` (100V) is from p. 1 Table 1 (`VDS`; also `V(BR)DSS` min 100 V in Table 4 p. 4); Table 2 has no `VDS` row.
`limits.csv` `amps` and `watts` are `-` because Table 2 (p. 3) gives only case-referenced limits (`ID` = 180 A at TC=25/100 C; `Ptot` = 375 W at TC=25 C), no TA=25 C ratings.
`case_amps` is 180 A (flat to TC=100 C in Diagram 2, likely package-limited, though no separate silicon-limited number is printed); `case_amps_package` is `-`.
`theta-ja` (40 K/W, p. 3 Table 3) uses the largest copper area (6 cm² FR4, 40x40x1.5 mm, 70 um, vertical in still air); minimal footprint is 62 K/W.
Table 2 (p. 3) also lists `EAS` max 1166 mJ (ID=100 A, RGS=25 ohm), updated in Rev. 2.3. Table 4 has no hot `RDS(on)` row (`on_ohms_hot` = `-`; Diagram 9 p. 8 plots curve).
Table 4 `gfs` uses `|VDS|>2|ID|RDS(on)max` (not numeric, so `vds=-`); Table 6 uses VGS=0..10 V, VDD=50 V, ID=100 A for `Qg`, `Qgs`, `Qgd`, `Vplateau`.
Fig. 1 (p. 10, `Z8B00134765` Rev. 01, `05-11-2007`): `L1`=0.70..1.60 mm (tab protrusion), `L2`=1.00..1.78 mm, `c`=0.33..0.65 mm, `c2`=1.17..1.40 mm; `F6` (0.70..0.90 mm) is pad gap so `land_pitch`=`-`; `F2/F4` are `land_below_across`/`land_below_along`.
