# TPS62933
- Datasheet `SLUSEA4D` (Jun 2021, rev Aug 2022) covers TPS62932/33/33F/33O/33P; `notes` omits `.A` lead-finish variants from p. 44 addendum (dated 31-Oct-2025).
- Package: named `SOT583` (`DRL`, 1.60x2.10 mm nom, pp. 1, 3, 6) and `SOT-5X3` on outline `DRL0008A` (p. 48); standoff 0.00-0.05 mm, lead thickness 0.08-0.18 mm. `land_outer`/`land_inner` not drawn (p. 49).
- Addendum `Op temp` (p. 44) is -40..150 C (entered as `ambient` per rules); p. 1 and p. 5 specify `TJ = -40..150 C`.
- Variant diffs omitted from `values.csv` (`TPS62933DRLR`): `932` (2 A, `I_PEAK_MIN` 0.53 A, `I_HS` 2.8/3.4/4 A, `I_LS` 2/2.5/3 A); `933F` (FCCM, `IQ` 125 uA typ, `I_LS_NOC` 1.2/2.4/3.6 A, no spread spectrum); `933P` (pin 7=`PG`, `TSS`=2 ms typ); `933O` (pin 7=`PG`, `TSS`=2 ms typ, OOA `fSW_min`=30 kHz, `IQ` 45 uA typ).
- Transients/extra limits (p. 5): `SW` <10 ns abs -3..33 V, op -3..32 V; `BST` op -0.1..`SW`+5.5 V; `BST-SW` abs -0.3..6 V, op -0.1..5.5 V; ESD CDM ±500 V; storage -65..150 C.
- Thermal (p. 6): `RθJA` 112.2 C/W JEDEC (EVM 60.2 C/W), `RθJC(top)` 29.1 C/W, `ψJT` 1.6 C/W, `ψJB` 19.2 C/W. `VFB` (p. 6): 792/800/808 mV (25 C), 788/800/812 mV (0..85 C), 784/800/816 mV (-40..150 C).
- `EN` (pp. 6, 21): `Ip`=0.7 uA typ (`VEN`=1.0 V), hysteresis `Ih`=1.4 uA typ (`VEN`=1.5 V, entered as `enable_current`; total on-state `Ip+Ih`=2.1 uA per Eq. 4-5). `RT` (pp. 7, 20): open=500 kHz, GND=1200 kHz, 71.5 kΩ=310 kHz, 9.09 kΩ=2100 kHz; `tON_MAX`=7 us typ; spread spectrum ±6%, `fm=fSW/128`.
- `SS`: min 6.8 nF (~1 ms), do not float (pp. 4, 29); Fig 10-1 (p. 28) uses 33 nF (5 ms), 2x10 uF+100 nF input, 6.8 uH, 2x22 uF+100 nF output for 5 V/3 A.
- `hiccup_wait` is `-` (`t_hiccup_OFF` = `10.5 x tSS`, `t_hiccup_ON` = 256 us typ, pp. 7, 25); `shutdown_release` not printed directly (`TSHDN`=165 C, `THYS`=30 C typ).
