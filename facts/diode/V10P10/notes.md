Official Vishay datasheet `https://www.vishay.com/docs/89006/v10p10.pdf` (Doc 89006, Rev `07-Jan-2021`, 5 pages incl. disclaimer p.5 dated `01-Jan-2026`).
`ambient` in `source.csv` is `-` because the datasheet specifies only operating junction temperature `TJ` (`-40C..150C`, p.1), not ambient `TA`.
`V10P10HM3_A/H` and `V10P10HM3_A/I` are AEC-Q101 qualified automotive grades (p.2); `-M3/86A` and `-M3/87A` are commercial grade; `86A`/`H` are 7" reel 1500, `87A`/`I` are 13" reel 6500.
Pins: `1` (Anode 1) and `2` (Anode 2) are `A`; large cathode tab (`K` on p.4 drawing) is recorded as `EP,K,passive`.
Max ratings p.1 also note `EAS=100 mJ` (`IAS=2.0A, TJ=25C`) and `IRRM=1.0 A` (`tp=2us, 1kHz, TJ=38±2C`). `watts` and `esd-hbm` are not specified.
`forward_curve` read from Fig. 3 (`TJ=25C`, orange) at 0.1A/1A/10A (`0.31V`/`0.39V`/`0.62V`); matches table `VF=0.625V` at 10A.
`reverse_curve` read from Fig. 4 at 20% of `VRRM` (`20V`) for `TJ=25C` (`4.8uA`) and `TJ=125C` (`2.8mA`, curve closest to `100C`). Table `IR` p.2 lists `TA=25C` and `TA=125C` (entered as `tj=25C`/`tj=125C` per §10).
`capacitance` is curve-only (Fig. 5, p.3, ~160pF at 20V / ~100pF at 100V), so `-` in `values.csv`; `RθJA=60 C/W` is on recommended PCB 1 oz pad layout (p.2).
`SMPC (TO-277A)` mounting pad layout (p.4) has asymmetric pads so `lands.csv` is provided and `land_*` in `case.csv` are `-`. Note `0.041 (1.04)` mm runs from pad 2 centerline to package centerline (`x=±1.04` mm, verified by zoom crop `p04_land_zoom.png`); `p.4` prints `MIN.` for pad sizes `4.80×4.72` and `1.40×1.27 mm`.
