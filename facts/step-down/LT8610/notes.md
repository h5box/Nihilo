Source: LCSC mirror of Linear Technology datasheet `8610fa` (Rev A, `10/13`; ADI later rebranded LT8610). Packing qty for tube and `#TRPBF` is not printed (links to linear.com/tapeandreel/).
`LT8610EMSE#PBF` order table prints `-40C..125C`, while Note 2 (p. 3) states E-grade is guaranteed `0C..125C` TJ and assured by design `-40C..125C` TJ.
`BIAS` is `power-in` (supplies internal 3.4 V regulator when `VBIAS > 3.1 V`), with `operating` left `-`; `PG` `max` current is `-` (only `Rpull-down` at `VPG = 0.1 V`); `SW` has no abs-max voltage printed.
`quiescent_current` is Burst Mode (`VEN/UV = 2 V, Not Switching, VSYNC = 0 V`: 1.7 uA typ, 10 uA max); p. 1 headline `2.5 uA` includes FB divider at 12 VIN to 3.3 VOUT; pulse-skipping (`VSYNC = 2 V`) is 0.24 mA typ / 0.5 mA max.
`light_load` is `skip` (`SYNC` selects Burst Mode vs pulse-skipping; p. 16 states no forced continuous mode). `overload` is `limit` (peak switch current limit plus frequency foldback while FB is low; no hiccup or latch).
`good_rise`: p. 3 prints `PG Lower Threshold Offset from VFB` (`VFB Rising`) as `-6 / -9.0 / -12 %`, written as share of output `88 / 91.0 / 94 %`; `good_fall` is `-` (table gives `PG Hysteresis = 1.3 %` only).
`lockout_*` are `-` (`INTVCC UVLO` 2.5/2.6/2.7 V is for the internal rail; `VIN UVLO` is only a p. 7 curve; `Minimum Input Voltage` on p. 2 is 2.9 V typ / 3.4 V max).
`duty_most` (`> 99 %`, p. 13) and `shutdown_temperature` ("will exceed 150 C", Note 3 p. 3) are placed in `least` per Rule 4.
Misprint in p. 12 Table 1: row between `1.2` and `1.6 MHz` prints `14` instead of `1.4` (`RT = 28.0 kohm`).
