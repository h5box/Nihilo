Source: official XLSEMI XL6009 Rev 1.1 datasheet (no document number or date printed), retrieved from wiltronics.com.au; xlsemi.com no longer lists XL6009 (only XL6007/6008/6012/6019 and XL6107–6110).
TO263-5L tab: Fig. 2 (p. 2) labels the metal tab `SW` (added as `EP,EP,analog` in `pins.csv` and counted in `pads=6`). p. 4 Absolute Max table does not name the tab separately (`-,-`).
Temperature & packing: p. 4 Ordering Information leaves Package and Temperature Range blank, and p. 5 EC header states only `Ta = 25°C` (no range), so `ambient` is `-`; only `TJ = -40°C to 125°C` is printed. Packing counts are not stated (only `Tube` / `Tape & Reel`).
`over-supply`: p. 4 prints `VFB` and `VEN` max as `Vin`, entered as `over-supply` `0V` with `counts_from = VIN`.
`amps`: no continuous output current rating is promised in recommended conditions (4 A is switch current limit; Fig. 4/5 show an 18.5 V / 2.5 A boost example).
`enable`: p. 5 lists `EN Pin Threshold` `High = 1.4 V` and `Low = 0.8 V` in TYP only (`enable_rise`/`enable_fall`); `EN Pin Input Leakage Current` is `3/10 uA` for both `IH` (`VEN=2V`) and `IL` (`VEN=0V`).
Passives (p. 3 Fig. 4 boost example): `L = 33 uH/4A`, `CIN = 47 uF/50V` (with parallel `105` 1 uF ceramic), `COUT = 220 uF/50V` (with parallel `105` 1 uF ceramic), external Schottky diode `D1 = 1N5824`.
Unspecified blocks: UVLO, OVP, soft-start time, thermal shutdown temperature, `FB` leakage, and `VOUT` range are mentioned qualitatively (pp. 1, 3) without numeric values.
Package drawing (p. 8, TO263-5L): `L` (`15.11–15.37 mm`) is overall span; `L2` (`1.40 mm max`) is tab protrusion past the body (`tab_length`); `F` (`6.60–7.11 mm`) is entered as `tab_width` (drawing is not strictly to scale). No land pattern is printed.
Minor typos in datasheet: p. 4 `in the par number`, p. 3 `Slop Compensation`, p. 5 `Khz`.
