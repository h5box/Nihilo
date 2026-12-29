1. Official Vishay datasheet Doc 88984, Rev. 24-Apr-2020 (5 pp., p. 5 is legal disclaimer Doc 91000 Rev. 01-Jan-2026) from vishay.com/docs/88984/ss5p10.pdf; fetched politely after robots.txt check.
2. Datasheet gives operating junction and storage temperature TJ, TSTG = −55..+150 °C only (no ambient operating range), so source.csv ambient is -.
3. SS5P10HM3_A/I and SS5P10HM3_A/H are AEC-Q101 automotive qualified (note 1, p. 2); other specs are identical to commercial M3 parts. SS5P9 has no full orderable part numbers printed in the ordering table.
4. SMPC (TO-277A) has 3 asymmetric pads labeled K (cathode heatsink), 1 (anode), 2 (anode) tied internally as a single diode; land_* in case.csv are - because lands.csv gives exact top-view pad coordinates (origin at bottom center, y=0 at bottom edge of anode pads).
5. body_along uses 4.25..4.35 mm (main molded body width); the wider 4.45..4.75 mm dimension on p. 4 includes the protruding side tie-bar stubs.
6. Fig. 1 (p. 3) derating knee for IF(AV)=5.0 A is TL ≈ 134.5 °C (measured at cathode band terminal; verified by linear fit on curve slope).
7. Fig. 3 (p. 3, TJ=25 °C) gives forward_curve 0.34 V @ 0.05 A, 0.47 V @ 0.5 A, 0.84 V @ 5.0 A (table gives 0.832 V typ). Fig. 4 (p. 3, VR=20% = 20 V) gives reverse_curve 0.46 uA @ 25 °C and 1.0 mA @ 125 °C (no 100 °C curve printed).
8. Electrical table (p. 2) prints RθJA=65 °C/W (typ, 1 oz. pad layout) and RθJL=3 °C/W (typ). No watts or ESD HBM rating is printed.
