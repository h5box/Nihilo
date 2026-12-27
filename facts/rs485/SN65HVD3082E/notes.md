Temperature contradiction: p1/p7 (Recommended Operating Conditions) give TA -40 to 105 C for SN65HVD3082E D package, while p27 addendum Op temp gives -40 to 85 C (source.csv uses p27, limits.csv uses p7 per forms.md).
Bus-pin ±15 kV ESD (p6) is HBM, not IEC 61000-4-2, so esd-bus is -; p6 also lists HBM ±4 kV (all pins -> esd-hbm), CDM ±1 kV, and EFT ±4 kV (IEC 61000-4-4). p21 10 kV IEC 61000-4-2 is for an external TVS circuit.
Abs max (p6) includes transient pulse ±50 V on A/B through 100 ohm (15 us, 1% duty, Fig 7-13) and receiver output current ±24 mA (recommended IO is ±8 mA R and ±60 mA driver A/B on p7).
watts is - (no 25 C ambient PD rating; p9 P(AVG) 203 mW is at TJ=130 C, RL=54 ohm, VCC=5.5 V, 50% duty max rate). Thermal values use Table 6.5 (SNx5HVD3082E), not Table 6.4 (3085E/3088E); RθJC(top) is 55.1 C/W (no RθJC(bot)).
bus_current lists VCC=5 V and VCC=0 V rows; first row (VCC=5 V) is recorded per rule 6(d). Unpowered (VCC=0 V) max is 0.125 mA at 12 V and 0.05 mA at -7 V (p8, where test condition prints VIH instead of VI).
receiver_delay uses tPLH (75 ns typ, 200 ns max) as first printed on p10; tPHL is 79 ns typ, 200 ns max. Misprint on p10: HVD3086E printed under tPLH instead of HVD3088E.
p17 states internal pull-down on DE and pull-up on D (no resistance values). p18 states open nRE disables receiver (acts high) without naming a pull-up resistor, while p8 IIH/IIL on nRE are -30 uA typ / -60 uA min.
Low-power shutdown mode (DE low, nRE high) is entered after 60 to 300 ns (assured >=300 ns, p22); shutdown wake times (p9/p10) exceed normal enable times.
Extra SOIC-8 orderables on p27 include obsolete ED variants and SN65HVD3085EDR/SN65HVD3088ED(R)/SN75HVD3082ED(R); .A and G4 plating suffixes omitted.
