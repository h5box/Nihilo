Shared datasheet SLLSFS8A covers TCAN3413 (pin 5 = VIO) and TCAN3414 (pin 5 = SHDN); TCAN3413DR.A omitted per TI plating suffix rule, TCAN3413DDFR (SOT-23-THIN) and TCAN3413DRBR (VSON) are different packages, and TCAN3414DR differs in pin 5/shutdown mode so only TCAN3413DR is in source.csv.
`data_rate`: p.1 notes certified EMC up to 5 Mbps and up to 8 Mbps in simpler networks; p.10 FD timing includes tBIT(TXD)=125 ns (8 Mbps) with min/max limits based on characterization.
`ambient`: Section 5.4 (p.4) specifies TJ (-40 to 150 °C) only; `ambient` (-40 to 125 °C) is from Package Option Addendum (p.31) Op temp.
`watts`: no max package power dissipation at 25 °C ambient; Section 5.7 (p.6) prints only typical normal-mode average dissipation (50 mW at 250 kHz, 60 mW at 2.5 MHz).
`max` on RXD uses the TCAN3413-specific rows (±1.5 mA, p.4), not the ±2 mA rows; `TXD` and `STB` logic levels are referenced to VIO (written in `xVCC` per forms.md); internal pull-up ohmic values are not given.
`current_standby` uses the widest temperature row TJ <= 150 °C (1/4 uA, p.5); TJ <= 85 °C is 1/2 uA and TJ <= 125 °C is 1/3 uA.
`delay_*` and `loop_delay` use the first row (VCC=VIO=3..3.6 V); lower-VIO rows (2.25..2.75 V and 1.71..1.89 V) are slower (pp.8-10).
`lockout` uses UVCC(F) (2.5/2.65 V, p.5); UVCC(R) is 2.75/2.9 V (p.5) and VIO UVLO is 1.4/1.5 V falling, 1.6/1.65 V rising (p.6).
D0008A (p.42) controlling dimensions are in inches; mm in brackets used per forms.md. `VOD(REC)` at RL=60 ohm prints -120 to 12 mV (p.6); form uses the no-load row (-50 to 50 mV).
