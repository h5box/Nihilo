Body (p1-32) is SLVSET3D, revision D, October 2020; TI appends a newer Package Option Addendum (9-Nov-2025, p33) and DSK0010A drawing (4218903/C 09/2025, p37-39).
`boost_current`: p1 states "> 400-mA output current for VI >= 2.0 V, VO = 3.3 V" without separate buck/boost numbers; recorded as `least=400 mA` at `vin=2.0V..` (`vout=3.3V`) per §1.4. Note p4 §6.3 lists `IO` MAX `0.4 A` at `VI >= 2.0 V, VO = 3.6 V`.
`ambient`: p4 §6.3 gives `TA = -40..85 °C` (`TJ = -40..125 °C`), whereas p33 ordering addendum gives `Op temp = -40 to 125 °C` (used in `source.csv`).
`enable_rise` / `enable_fall`: p5 places EN/SEL `VIH` (1.2 V) under MAX and `VIL` (0.4 V) under MIN, so per forms.md §9 they go in `enable_rise` / `enable_fall` rather than `enable_high` / `enable_low`.
`switch_limit`: p5 has two operating `Peak current limit (Q1)` rows (1.33/1.45/1.6 A at VI=1.8V, VO=3.6V, unlimited; 0.15/0.29/0.51 A at VI=3.6V, VO=3.3V, 100-mA limit) plus startup limit (0.35/-/0.83 A); first operating row taken per §1.6.d.
`softstart_time`: p6 gives only `t_w(SS)` step duration (100/125/150 µs); p12 Table 7-1 gives `t_r(SS)` ramp-up time by VO (0.5 ms at 1.8 V up to 4.5 ms at 5 V), first row (1.8 V) taken per §1.6.d.
`output_current_own`: not tabulated in §6.5 (only curve Fig 6-2 on p7, not marked `curve`). `disconnects`: datasheet makes no explicit claim of load disconnect when disabled, so `no` per §1.5.
`input_capacitor` / `output_capacitor`: p4 §6.3 lists MIN effective capacitance after DC bias (`5 µF` / `10 µF`), while p20 (and p1, p18) recommends nominal `10 µF` / `22 µF`.
