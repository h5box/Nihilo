SLVSET8A (Aug 2019), addendum 10-Nov-2025; `.A` orderable variants omitted per forms.md.
Pin 8 differs: TPS25962x `OVCSEL` (`analog`: GND=3.83 V, 400 kohm=5.69 V, open=13.77 V OVC typ); TPS25963x `OVLO` (`input` divider).
`limits.csv`: `IN` abs max is 22 V at TA=25 C (21 V full range); `IN` rec op fn(1) limits TPS25962x to selected OVC; `dVdt` 4 V rec row is cap rating, not pin voltage; `ambient` from p39 Op temp (p1/p5 give TJ).
`theta-ja`: 52.7 C/W EP soldered (119.8 C/W unsoldered); p6 gives psi_JB (27.1/68.1 C/W), not R_thetaJB; `TJ` abs max is Internally Limited.
`on_ohms`: first row `VIN<4V` (97/143.4 mohm) per Rule 6d; `VIN>4V` is 89 mohm typ (p1 headline) and 131 mohm max (-40..125 C).
`shutdown_current`: first row `VIN<4V` (0.1 uA max) per Rule 6d; `VIN>=4V` is 0.4 uA typ and 1.132 uA max.
`limit_constant`: `-`, eq.5 (p22) is `RILM = 903/(ILIM-0.0112)`; `7.87kohm` row is `-40C<=TA<=80C`; `ICB` 1.5 A max is for `RILM` short to GND.
`fast_trip` (1.5x, p23) clamps rather than opens; `clamp_voltage` uses first row `OVCSEL=GND` (400 kohm: 5.45 V, open: 13.58 V typ); `slope_open` uses first row `VIN=2.7V` (5 V: 42.7, 12 V: 75.1 V/ms); `monitor_gain` uses first row `0.13A` (2 A: 657.15 uA/A typ).
`slope_gain` (`GDVDT`, p7) misprints unit `V`; Fig 19 (p12) and block diagrams (p17/p18, `x21`) show dimensionless gain (`x`).
`reverse`: `diode` from single NMOS with bulk at OUT on p17/p18 (no RCB stated; parallel diode drawn backwards IN->OUT). `case.csv` thermal land is copper 2.95x4.90 mm (mask opening 2.40x3.10 mm, p46).
