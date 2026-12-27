`torexsemi.com` is on the skip list; primary PDF is `ETR03041-016b` (`static.chipdip.ru`, 27 pp.; p.27 is an appended Mouser listing, excluded from ordering).
No publication date is printed in `ETR03041-016b` (PDF ModDate 2023-06-13) or `ETR0341-008` (PDF CreationDate 2009-09-10); p.2 gives an ordering key with no full part numbers in pp.1-26.
`016b` p.24 links to `torexsemi.com` for SOT-25 outline and power dissipation, so Torex `ETR0341-008` (DigiKey) is attached as document `_b` for `case.csv` (B24), `theta-ja`, and `junction` (B26).
`watts` (p.4, SOT-25) lists 250 mW (IC only), 600 mW (40x40 mm std board, matching B26 166.67 C/W), and 760 mW (JESD51-7); rule 6d selects 250 mW (first printed).
`junction` 125 C comes from B26 ("Board Mount (Tj max = 125C)") and is absent from p.4 Abs Max; `junction_most` left `-`. Note TTSD 150 C typ (p.6) exceeds 125 C.
`amps` uses p.5 `IOUTMAX` MIN 1000 mA (TYP 1200 mA; p.1 headline 1000 mA); continuous 1 A on SOT-25 is thermally limited by Pd.
`output_voltage` is HS mode (30 mA, 3.2670..3.3330 V); PS mode (0.1 mA) is wider (3.2340..3.3660 V, x0.98..x1.02). `output_tolerance` (-1..1 %) is from p.1 Features.
`shutdown_current` and `enable_current` print -0.1 MIN to 0.1 MAX uA (magnitude 0.1 uA max); `reverse` is `diode` from the VOUT->VIN parasitic diode drawn on p.2.
`input_capacitor`/`output_capacitor` from p.11 row 3.00-3.50 V (CIN 4.7/10/22 uF; CL=4.7 uF at CIN=10/22 uF, 47 uF at CIN=4.7 uF; p.1 shows 10/10 uF).
`CE=OPEN` is undefined/unstable for A/B series (p.3, p.11), so `enable_open` is `-`. Neither PDF includes a SOT-25 land pattern or an ESD HBM rating.
