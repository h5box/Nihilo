Source: authorized distributor RS Components copy of Analog Devices Rev. 0 (`D10203-0-4/12(0)`, April 2012, 32 pp); `analog.com` is on the skip list, `farnell.com` timed out, `mouser.com` returned HTTP/2 INTERNAL_ERROR, and `lcsc.com` returned a JS viewer shell.
`packing` in `source.csv` is `-` because the Ordering Guide (p32) prints `Ordering Quantity` `98` (non-`-R7`) and `1,000` (`-R7`) without stating `tube` or `reel`.
`limits.csv`: `amps` is `10mA` from Table 4 Sourcing capacity (p4; sinking is `-10 mA`, no separate AMR/ROC current). `esd-hbm` is `-` (p9 shows only an ESD caution box with no voltage). `VOUT` is omitted from AMR Table 9.
`dropout`: Table 4 (p4) specifies `500 mV` max at both no load and `IL = 2 mA` for ADR4525 (the p1 headline `300 mV at 2 mA` applies only to `VOUT ≥ 3 V`).
`accuracy`: B grade prints `±0.02%` (`500 µV`); `output_voltage` `least`/`most` are `-` because volts bounds are not printed. `load_regulation` is sourcing (`0 mA to +10 mA`); sinking (`0 mA to -10 mA`) is `60/120 ppm/mA`.
`theta_jc_bottom` is `-` because SOIC-8 (`R-8`) has no exposed pad below; Table 10 (p9) prints `θJC = 42 °C/W`. Rev. 0 has no recommended land pattern (`land_*` all `-`).
Pin 8 `TP` ("Test Pin. Do not connect.") is `no-connect`.
Note: newer revisions (e.g. Rev. G, July 2025) exist on `analog.com` / `farnell.com` (inaccessible from this environment) and add C/D/W grades and LCC packaging not in Rev. 0.
