Document SLVSF66A (Rev A, December 2019; addendum 10-Nov-2025, pack materials 15-Jul-2025). `.A`/`G4` suffixes excluded from `source.csv`.
`amps` is `-` because no continuous/RMS output current is tabulated (`OUT1`/`OUT2` abs max says Internally Limited; `peak-amps` is 6 A in Section 6.3 with thermal-limit footnote).
`CPH`/`VCP` abs min is `VVM - 0.3 V` (relative to `VM`, omitted from `over-supply`). `IPROPI` prints two abs max rows (-0.3..5.75 V and -0.3..`VVM + 0.3 V`); both are recorded. `GND` to `PGND` abs max difference is -0.3..0.3 V.
Section 6.3 `VIN` prints `EN/IN1, MODE, nSLEEP, PH/IN2` (`MODE` typo for `IMODE`/`PMODE`); both `IMODE` and `PMODE` are given `operating` 0..5.5 V.
`both_ohms` is `-` (p.1 headline says 200 mohm HS+LS, p.6 table prints HS and LS separately as 100 mohm typ / 120 mohm max at 24 V, 25 C).
`limit_constant` and `sense_gain` are `-`: `ITRIP` is set by `VREF` and `RIPROPI` via integrated current mirror `AIPROPI` (450 uA/A on p.6; p.13/p.21 examples print 455 uA/A).
`PMODE` is tri-level (`VTIZ` 0.9/1.1/1.2 V; internal 44 kohm pulldown to GND and 156 kohm pullup to 5 V), so `input_ohms`/`input_pull` are `-` (`input_current` max 150 uA). `IMODE` is quad-level (0..0.45 V, 20 kohm, 62 kohm, 2.5..5.5 V; 136 kohm pulldown, 68 kohm pullup), excluded from binary `inputs`.
`PWP0016J` land pattern (p.40) defines a solder-mask-defined thermal pad: copper metal is (3.4) x (5) mm (Note 8, recorded), while the solder mask opening is (2.46) x (3.55) mm.
