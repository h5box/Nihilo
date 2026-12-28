Shared datasheet SBVS045C covers TPS2112A and TPS2113A; omitted `.A`/`.B`/`G4` plating suffixes per TI rule, kept `TPS2113APW` (tube 150) and `TPS2113ADRBT` (reel 250) in source.csv; `TPS2112A*` differs in switch resistance/current limit.
MISPRINT in Dissipation Ratings (p.2): SON-8 (DRB) prints `2.50 mW` at TA<=25 °C and `1.38 mW` at TA=70 °C (clearly meant `2.50 W` and `1.38 W`, matching 25.0 mW/°C derating and `1.0 W` at TA=85 °C); copied `2.50mW` verbatim per forms.md §1 rule 11.
`pins.csv` uses a `part` column because `TPS2113ADRBR` (VSON-8) has a 9th pad `EP` tied to GND while `TPS2113APWR` (TSSOP-8) has 8 pads only.
`amps`: `TPS2113APWR` is 1.25 A (rec. op., p.3; 1.5 A abs max, p.2); `TPS2113ADRBR` is 2 A at TJ<=105 °C (rec. op., p.3; 2.5 A abs max, p.2).
`operating` `IN1 IN2` uses 1.5..5.5 V (p.3, requires the other supply >=2.8 V; otherwise minimum is 2.8 V). `max` on `STAT` uses 2 mA (`II(STAT)` test current for `VOL<=0.4 V`, p.4); abs max sink is 5 mA (p.2).
`on_ohms` uses TJ=25 °C typ (84 mohm) and TJ=125 °C max (150 mohm); TJ=25 °C max is 110 mohm (p.3).
`quiescent_current`, `shutdown_current`, and `leakage` use IN1 at 5.5 V (IN2 values are identical, pp.3-4). `enable_current` uses `nEN = Low` source current (0.5/1.4/5 uA, p.3); `nEN = High` sink is 1 uA max.
`lockout_*` uses Internal VDD UVLO (higher of IN1/IN2, p.4); per-input IN1/IN2 UVLO is 1.15/1.25 V falling, 1.30/1.35 V rising, 30/57/65 mV hyst (p.4).
`theta-ja`, `theta_jb`, `theta_jc_bottom` are not printed; `junction_most` is `Internally Limited` (p.2) -> `-`. `shutdown_temperature` (135 °C) and `shutdown_release` (125 °C) appear in the MIN column on p.5.
