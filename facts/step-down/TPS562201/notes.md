Read from TI `SLVSD91B` (Sep 2020, Addendum 10-Dec-2020, chipdip mirror); web search shows newer `SLVSD91D` (Sep 2024) on ti.com (not fetched).
Embedded package drawing `4214841/C` on p24-25 carries date `04/2022`.
10-ns transient ratings (p4): abs max `VBST` -0.3..27V, `SW` -3.5..21V; recommended `VBST` -0.1..26V, `VBST(vs SW)` -0.1..6.0V, `SW` -3.5..20V.
ESD CDM (p4): 1500V. Thermal `RθJC(top)`=42.3 C/W, `ψJT`=2.6 C/W, `ψJB`=16.3 C/W (no bottom exposed pad, so `theta_jc_bottom` is `-`).
`VFB` threshold is 749/768/787 mV in CCM (p5); Eco-mode threshold is 774 mV typ (10 mA, p5). `IVFB` max printed as ±0.1 uA (sign omitted per rule).
`Iocl` (2.4/3.2/4.0 A, p5) is a valley current limit (p10), entered as `low_limit`.
`hiccup_wait` is `THICCUP_RE`=15 ms (p5, "restart after the hiccup time" p10); `THICCUP_WAIT`=1.8 ms (p5) and UVP delay 24 us (p10).
`VFB VOLTAGE AND DISCHARGE RESISTANCE` subheading appears on p5 with no discharge-resistance row printed, so `discharge_ohms` is `-`.
`input_capacitor`: Figure 8-1 (p12) uses 2x 10 uF (20 uF, optional 0.1 uF C3); p14 recommends "over 10 uF" ceramic (`least=10`). `output_capacitor`: Table 8-2 gives 20..68 uF (Fig 8-1 at 1.05 V uses 2x 22 uF).
`enable_open=off` inferred from p3 ("must be pulled up to enable") and `REN`=400 kohm to GND (p5).
