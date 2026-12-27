Two DGQ package outlines appear in SLVSA86D without mapping to order numbers: DGQ0010H (p. 50-51, EP 1.45..1.75 x 1.92..2.22 mm) and DGQ0010D (p. 53-54, EP 1.63..1.83 x 1.69..1.89 mm). case.csv uses DGQ0010H (first printed); land_below uses the copper pad (2.2 x 3.1 mm), not the solder mask opening (1.75 x 2.22 mm).
Orderable .A/.B lead-finish variants of DGQ/DGQR and all DRC (VSON-10) order numbers are omitted per forms.md. Only DGQ and DGQR (HVSSOP-10) are listed.
Page 4 Abs Max lists PH 10-ns transient (-5 V to 65 V) and PAD-to-GND (+/-200 mV), omitted from limits.csv. No continuous power dissipation rating is printed (removed in Rev A per p. 3).
Page 4 has no PWRGD recommended current or VOL row; max=10mA uses Abs Max sink current (p. 4). Page 6 lists on-resistance 50 ohm max at I(PWRGD)=3mA.
Page 5 prints error amplifier gm as 310 uS and COMP-to-switch gm as 10.5 S; values.csv uses equivalent uA/V and A/V units. Slow-start gm is 70 uS.
Overload (p. 11, p. 21) combines cycle-by-cycle peak current limit with frequency foldback (dividing fsw by 8, 4, 2, 1 as VSENSE drops), not current-limit foldback.
Page 14 text gives EN pull-up I1=0.9 uA and Ihys=2.9 uA (matching p. 5), whereas Fig. 27/28 (p. 15) show 1.18 uA and 3.35 uA.
duty_most=100% (p. 13) applies while BOOT-PH > 2.1 V. Page 22's 40 ns min on/off time applies to the RT/CLK sync input, not the power switch (tonmin=135 ns typ, p. 20).
input_capacitor=3..4.4 uF combines the 3 uF minimum effective capacitance (p. 33) and Figure 50's 2x2.2 uF=4.4 uF (p. 29); output_capacitor sums C6+C7=2x47 uF=94 uF (Fig. 50, p. 29).
Thermal shutdown (p. 5, p. 24) states 182C trip and reinitiates power-up below 182C with no hysteresis printed.
