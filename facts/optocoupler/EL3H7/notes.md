Source: Everlight official DPC-0000031 Rev.11 (footer release date 16. Nov. 2024; approval stamp 11/22/2024).
Order info (p.6) prints only the ordering key `EL3H7(X)(Y)-VG` (no full order codes tabulated), so source.csv lists only the two requested numbers; `-VG` adds VDE approval (No. 132249, p.1) and halogen-free green compound.
`junction`, `esd-hbm`, `common_mode`, `working_voltage`, and `creepage` are not printed anywhere in the datasheet (`-`).
`watts` uses total power dissipation `PTOT=200 mW` (p.2 also gives input `PD=70 mW` derated above 90 C and output `PC=150 mW` derated above 70 C).
Fig 3 (`transfer_over_current`, VCE=5 V) and Fig 5 (`transfer_over_temperature`, IF=5 mA, VCE=5 V) are already normalized to IF=5 mA, TA=25 C.
Fig 10 (`fall_time_weak`): at RL=100 ohm Fig 10 shows TF ~5 us and TR ~3.2 us, swapped relative to the p.3 table (tr typ=5 us, tf typ=3 us); at RL=10 kohm both TF and TR converge at ~23 us.
p.7 also prints 5.20 TYP (lead shoulder width before foot bend) and 0.20 (lead thickness); `land_centres` is not directly printed (`-`).
`isolation` (3750 Vrms, 1 min AC per p.2 note *1) is in `typical` because Table p.2 has a single Rating column without min/max.
