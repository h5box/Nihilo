`enable_open`: set `off` from `REN` (800 kΩ internal pull-down to GND, p6 and p11 block diagram) plus Pin Functions p4 ("Logic low level disables the device"); no prose sentence explicitly states floating-EN behavior.
`enable_rise`/`enable_fall`: EC p6 puts `VENH` (1.2 V) in MAX and `VENL` (0.4 V) in MIN, so per forms.md §9 they go in `enable_rise`/`enable_fall` rather than `enable_high`/`enable_low`.
`feedback_voltage`: p6 PWM row (1.186/1.204/1.222 V) taken as first line; PFM row is 1.212 V typ.
`switch_limit`: p6 PFM row (10.0/11.4/13.0 A, MODE floating, RILIM=49.9 kΩ) taken as first line; FPWM row (MODE GND) is 7.2/8.7/10.5 A.
`frequency`: p6 first row (500 kHz, RFREQ=301 kΩ) taken; second row is 2000 kHz at RFREQ=53.6 kΩ.
`on_ohms`: p10 Overview mentions 21.3 mΩ / 24.4 mΩ, which differs from EC table p6 (18.0/27.5 mΩ low-side, 19.5/29.7 mΩ high-side); table p6 used.
`output_capacitor`: Table 7.3 p5 gives 6.8 / 47 / 1000 µF; Fig 13 p15 uses 47 µF + 1 µF; §9.2.2.7 p18 text recommends three 22 µF capacitors.
`inductor`: Fig 13 p15 and Table 2 first row p18 use 1.2 µH; Table 7.3 p5 gives effective range 0.47 / 2.2 (nom) / 10 µH.
`RHL` addendum p27 is dated 10-Nov-2025 (appended to SLVSE52A Rev A, Nov 2018); `.A` variants omitted per forms.md §2.
`RHL` thermal pad 21 has notches/prongs on top and bottom (p32–p33); `below_across`/`below_along` list the main body (2.05×3.05 mm).
