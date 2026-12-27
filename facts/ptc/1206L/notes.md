Source: static.chipdip.ru mirror of Littelfuse 1206L datasheet (footer prints `Revised: GD. 02/26/24`, no document number), so `document` is `-`, `revision` is `GD`, `date` is `02/26/24`.
`1206L050YR` and `1206L110THYR` differ in height C (0.45..0.75 mm vs 0.30..0.60 mm on p. 4), so `case.csv` defines two cases: `1206-0.75` and `1206-0.60`.
Other full ordering numbers sharing `1206-0.75` (C = 0.45..0.75 mm) are listed in `source.csv`: `1206L035YR`, `1206L035/16YR`, `1206L050/15YR` (`1206L075TH` is 0.40..0.75 mm). `-A` automotive suffix is key-only and omitted.
`volts` is DC (`Vdc`: 6 Vdc for `1206L050YR`, 8 Vdc for `1206L110THYR`); `amps` (`Ihold`) is specified at 20 C still air.
`trip_current` (`Itrip`) is in `least` because p. 1 defines it as the minimum current at which the device will trip in 20 C still air.
`hold` (p. 2 Temperature Rerating) is in `typical` because that table prints one column marked "for reference only" without MIN/TYP/MAX (though p. 1 defines `Ihold` as maximum hold current).
`case.csv`: `span` and `body_across` both use `A` (3.00..3.40 mm); `lead_length` uses `D` (0.25..0.75 mm); `E` (0.05..0.45 mm) is the end castellation notch depth.
`lead_width` is `-` (terminals wrap the full chip width `B`, not separately dimensioned); `land_centres` and `land_outer` are `-` (only `land_inner`, `land_length`, `land_width` are printed).
Page 1 legend defines `Rtyp`, though the Electrical Characteristics table has no `Rtyp` column; p. 4 drawing example shows marking `N` ("1.0 amp rating"), which is absent from the p. 1 table.
