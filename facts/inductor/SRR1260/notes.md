Source is Bourns datasheet REV. 08/21 (p3) from LCSC (`datasheet.lcsc.com`); no separate document number is printed (p4 `C1753 05/17/18R` is the legal disclaimer code), so `08/21` is entered as both `revision` and `date`.
RS Online serves an older revision `REV. 05/11` (2 pages) whose table header says `Inductance 100 kHz`; REV. 08/21 General Specifications (p1) gives inductance test frequency/voltage `1 kHz/0.1 V` for `SRR1260-100M` to `-102K`, while the table `Test Freq. (MHz)` column (`2.52` for both listed parts) sits beside `Q (Typ.)`.
`volts` is `-`: the `0.1 V` on p1 is inductance test voltage, not an operating voltage rating.
`ambient` `-40C..125C` on p1 notes "(Temperature rise included)".
`case.csv`: p1 Product Dimensions gives a `7.0` mm TYP. gap between the underside terminals, which is not a `case.csv` item; `lead_length` is not printed and left `-`. Terminals sit within the `12.5 ± 0.3` mm body outline, so `span` equals body size.
`case.csv`: p2 Recommended Layout gives `REF.` values `2.9`, `6.8`, and `5.4` mm; `land_centres` and `land_outer` are not printed and left `-`.
`source.csv`: `differs` writes `tolerance=-30%..30%` / `tolerance=-10%..10%` for the `±30%` (`-1R0Y`..`-8R2Y`) and `±10%` (`-121K`..`-102K`) parts relative to `SRR1260-100M` (`±20%`), per `forms.md` §1.4 and §1.8.
