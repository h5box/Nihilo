Source: STMicroelectronics DS0684 Rev 14 (September 2024) via biakom.com (st.com refused per README).
`ambient` in source.csv is `-`: Table 1 specifies operating junction `Tj` (-55 to +150 C) and `Tstg` (-65 to +150 C), not ambient range.
`watts` (steady) and `theta-ja` are `-`: Table 1 gives only pulse `PPP` (600 W, 10/1000 us; p.1 also cites 4 kW, 8/20 us and 350 W at Tj max); Fig 12 is a single-pulse curve of Rth(j-a) vs copper area.
`esd-hbm` is `-`: p.1 mentions MIL-STD-883 method 3015 with no voltage rating.
`reverse` uses the 85 C max column (1 uA) per widest temperature rule; Table 2 also gives 0.2 uA max at 25 C.
`dynamic_ohms` uses the 10/1000 us `RD` max column; Table 2 also gives 8/20 us `RD` (SM6T36A: 0.427, SM6T15A: 0.078, SM6T68A: 1.503 ohm) and `aT` (9.9, 8.4, 10.4 x 10^-4/C).
`capacitance_curve` from Fig 7 (unidirectional, 1 MHz, 30 mVRMS, Tj=25 C) at VRWM: SM6T15A ~510 pF (12.8 V), SM6T68A ~81 pF (58.1 V); SM6T36A has no curve plotted in Fig 7.
`forward` is `-`: only Fig 10 curve is provided (not a `curve` item in forms.md).
`land_centres` is `-`: Fig 14 prints land_outer (5.84 mm), land_inner (2.60 mm), land_length (1.62 mm), and land_width (2.18 mm) only.
`pulse_power` is in `typical` because Table 1 has a single Value column without "max" on that row; note p.1 also prints 4 kW for 8/20 us.
