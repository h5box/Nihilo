`SLYS037A` (Rev A, Mar 2024), addendum 8-Nov-2025; `.B` variant (`TMAG6180EDGKRQ1.B`) omitted per forms.md.
`pins.csv`: `Q0`/`Q1` are `open-drain` digital Hall quadrant outputs (Table 4-1, p3); `SIN_P`/`SIN_N`/`COS_P`/`COS_N` are `analog` differential outputs; no logic input pins (`inputs` items all `-`).
`limits.csv`: `amps` is `1 mA` (`I_L` ±1 mA, p4 Sec 5.3); `max` for `Q0`/`Q1` is `1 mA` (`VOL` test current, p5 Sec 5.5, prioritized over abs max `I_OUT` ±10 mA on p4); `junction` `-40..170 C` from abs max (p4).
`turn`: `180 deg` for one electrical period of AMR sine/cosine outputs (p11); `360 deg` unambiguous range using Hall quadrant outputs `Q0`/`Q1` (p1, p27).
`output_low`/`output_high`: `-` (table p5 gives `V_out` p-p `57/62/67.5 %VCC` at 3.3 V, `55/60/65 %VCC` at 5.5 V, and `V_CM` `48/50/52 %VCC`, not min/max rails; 10%-90% VCC on p11 are fault diagnostic bands).
`linearity`: first table row `ANG_ERR_DYN_SE` at `3.3 V, 30 mT` (`0.1/0.35 deg`, p6) per Rule 6d; `ANG_ERR_DYN_DE` is `0.1/0.4 deg` at 3.3 V and `0.1/0.56 deg` at 5 V (p1 headline); uncalibrated max up to `1.52 deg` SE / `1.1 deg` DE.
`field`: `20 mT` min from p4 Sec 5.3; `1000 mT` (`1 T`) max from p1 Features (no max in table).
`delay`: `1.6 us` typ is AMR `t_del_amr` (p6; Hall `Q0`/`Q1` `t_pd` is `10 us` typ); `BW_3dB_amr=100 kHz` and `t_agc_update=1 s` (not digital `update` rate); `startup_time` `38/85 us` from p5 table (p1 headline `<40 us`).
`theta_jc_bottom`: `-` (p4 gives `R_thetaJC(top)=57.8 C/W` only; no exposed pad). `die_depth`: `0.24±0.065 mm` (p10 Fig 6-2 side view, top of package to top of die).
