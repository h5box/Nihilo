Read from Molicel's official 1-page Product Data Sheet Version 1.4 (URL in `source.csv`; no document number or issue date printed, PDF creation metadata 2023-06-14). An older unversioned copy (`INR18650P26A-V2-80087.pdf`, PDF date 2019-01-08) has identical ratings and curves.
`Discharge Current Maximum 35 A` is listed without specifying continuous vs. pulse or temperature conditions; no separate pulse rating is given, so `35A` is recorded under `amps` and `peak-amps` is `-`.
No discharge rate or minimum value is printed for the `2600 mAh` (`9.5 Wh`) typical capacity. Standard charge time is `1.5 hr`.
`discharge_curve` is read from the 0.52 A curve in Discharge Rate Characteristics (at 23 C, the only room-temperature curve; curve ends at 2.50 V around 2569 mAh, with % used scaled to that endpoint).
No cycle life rating is stated in the table; the Cycle Characteristics graph plots up to 500 cycles at 23 C (~91% at 10 A, ~89% at 20 A discharge).
Dimensions and mass are given only as maximums (18.6 mm diameter, 65.2 mm height, 50 g), cylindrical steel can, bare cell with no protection circuit or plug.
Energy density printed: 535 Wh/l volumetric, 190 Wh/kg gravimetric. Cell marking includes "NOT FOR E-CIG OR VAPE".
A separate 2018-08-17 confidential Approval Sheet (`INR18650P26A-01`, Ver. 1.2) hosted by DNK Power exists with tighter max mass (48.0 g), min capacity (2.5 Ah at 0.52 A), and nominal dimensions (18.30 ± 0.30 mm, 65.05 ± 0.15 mm); it was not mixed into these CSVs.
