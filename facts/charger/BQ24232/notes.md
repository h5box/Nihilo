limits.csv: `operating` for IN uses `IN operating voltage range` (4.35V..10.2V for bq24232; `IN voltage range` is 4.35V..26V with operation suspended above OVP). `max` for nPGOOD/nCHG uses VOL test current 5mA (p.11); absolute max sink current is 15mA (p.7).
values.csv: `slow_current` is `-` because Table 7.5 (p.10) only gives `KIPRECHG = 70/88/106 Aohm` (no A or % value; `2.5 mA >= IPRECHG >= 30 mA` is a misprinted test condition).
values.csv: `end_current` takes the default internal threshold (`0.09..0.11 * ICHG`, ITERM floating, non-USB100); USB100 default is `2.7%..4.0%`, and RITERM programs `0%..50%` via `KITERM*RITERM/RISET`.
values.csv: `again_threshold` copies signed `VRCH` offsets printed below `VBAT(REG)` (`-140/-100/-60 mV`, p.10).
values.csv: `dropout` is `VDO(IN-OUT)` at `IIN=500mA` (`VDO(BAT-OUT)` is 62.5mV max at 500mA, p.9). `timer` is default `tMAXCHG` with `TMR` floating (programmable via `10*RTMR*KTMR`).
values.csv: `standby_current` is `-` because `IIN(STDBY)` (50uA at 6V, 200uA at 10V, p.8) is USB suspend (`EN1=EN2=HI`, Q1 off), not end-of-charge; active `ICC` (1.5mA max) is measured at `VBAT > VBAT(REG)`.
values.csv: `enable_*` refers to active-low `nCE`; p.5 states ~285kohm internal pulldown but warns not to leave `nCE` unconnected (`enable_open=-`). `enable_current` uses `IIL=1uA` max at `VIL=0V` (on); `IIH=10uA` max at `1.4V` (off).
values.csv: `input_capacitor` and `output_capacitor` come from Pin Functions ranges (pp.5-6; OUT and BAT both specify 4.7-47uF); Fig. 22 uses 1uF (IN) and 4.7uF (OUT, BAT).
