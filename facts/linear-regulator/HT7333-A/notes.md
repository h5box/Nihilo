Datasheet `HT73xx Series` Rev. 1.60 (Aug 04, 2018) downloaded from ChipDip (`holtek.com` returned a robots/meta stub and was not queried again). Selection Table (p.1) prints `HT7318`..`HT7350` without `-A` and lists marking `73xx-A` for both SOT89 and TO92; `HT7333-A` and `HT7350-A` correspond to the `SOT-89-3` package (distributor listings C21583 and C7874).
`pins.csv` lists the 3 numbered pins (`1=GND, 2=VIN, 3=VOUT`); the datasheet has no separate pin/EP entry or electrical connection stated for the SOT-89 rear tab (`B = 1.35..1.83 mm`).
`amps` is `250 mA` from `IOUT(MAX)` (MIN column on pp.4-5, minimum guaranteed max output current) and p.1 Features.
`watts` is `500 mW` (`Power Consumption (*2)` for SOT89, p.2) with no ambient temperature printed; `theta-ja`, `junction`, and `esd-hbm` are not printed.
`operating` `VIN` gives only a maximum (`12 V`) in the EC tables (no minimum operating voltage row; test `VIN` is `4.3 V` for HT7333 and `6.0 V` for HT7350).
`dropout` (`90 mV` HT7333, `60 mV` HT7350 at `IOUT=40 mA`) is measured pulsed with `VOUT` within ±2% of target (pp.4-5 note `**`).
`load_regulation` is `1..80 mA` on HT7333 (p.4) vs `1..100 mA` on HT7350 (p.5). `input_capacitor` and `output_capacitor` (`10 uF`) are from the Application Circuit (p.5).
`case.csv` `lead_width` uses outer leads `F = 0.36..0.48 mm`; center lead `G` is `0.44..0.56 mm`. No recommended land pattern is printed (`land_*` are `-`).
