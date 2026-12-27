Datasheet is Vishay General Semiconductor document 88586, Revision 01-Apr-2020 (page 5 legal disclaimer is doc 91000, rev 01-Jan-2026).
`ES1D` is the listed number; `source.csv` also includes sibling `ES1A`..`ES1C` (same SMA case, differing in `volts`) and all 8 full `ES1D` ordering P/Ns from page 2 (`-E3` commercial, `-M3` halogen-free, `HE3_A`/`HM3_A` AEC-Q101; `61T`/`H` 7" reel 1800, `5AT`/`I` 13" reel 7500).
`ambient` in `source.csv` is `-` because only `TJ, TSTG` (-55 to +150 C) is printed; no separate ambient rating, `watts`, or `esd-hbm` is given.
`reverse` on p. 2 specifies `TA = 25 C` (5.0 uA max) and `TA = 100 C` (100 uA max) at rated DC blocking voltage (200 V for ES1D), entered under `tj=`. `reverse_curve` is `-` (ultrafast rectifier, not Schottky).
`recovery` uses the first printed `trr` row (15 ns max at IF=0.5 A, IR=1.0 A, Irr=0.25 A, matching p. 1). Second `trr` spec (IF=0.6 A, VR=30 V, dI/dt=50 A/us, Irr=10% IRM) is 25 ns max (TJ=25 C) and 35 ns max (TJ=100 C); Qrr is 10/25 nC max.
`forward_curve` read from Fig. 3 (p. 3) TJ=25 C curve at 0.01 A (0.54 V), 0.1 A (0.67 V), 1 A (0.83 V). `amps_temperature` (110 C, lead) read from Fig. 1 (p. 3).
Note minor datasheet inconsistency: thermal note 1 (p. 2) and Fig. 1 (p. 3) state 5.0 mm x 5.0 mm copper pads, whereas Fig. 6 (p. 3) labels 0.2" x 0.2" (5 mm x 7 mm).
