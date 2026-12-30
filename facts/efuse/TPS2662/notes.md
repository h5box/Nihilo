Edition SLVSDT4F (December 2021). Rev F history (p2) claims ISHDN moved to Sink Current, but Table 7.1 (p5) still lists ISHDN in Source current (internally limited).
RTN (pad 5) is internal control ground reference separated from system GND by reverse input polarity FET; connecting RTN to GND disables reverse polarity protection and damages the device (p24). PowerPAD (EP) ties to RTN plane, not GND (p4, p32, p35). Both RTN and EP are marked analog, not ground, and limits.csv records RTN abs max (-60V..0.3V to GND).
Table 7.1 (p5) gives [IN, OUT, FLT, SHDN] to RTN (-0.3V..62V) and [UVLO, OVP, dVdT, ILIM] to RTN (-0.3V..5V); OUT low for TPS26624/25 is -(60-VIN) to GND; 10 ms transient IN/IN-OUT is -70V..70V at TA=25C.
nFLT has no recommended or VOL test current; max uses 10 mA abs max (p5, p29). Table 7.5 tests R(FLT) at I(FLT)=5 mA sinking (p7).
enable_open is on: Table 7.5 gives V(SHDN)=2.39..3.1 V at 0.1 uA (>1.8 V rising max), block diagram (p16) and Figs 9-15/9-16 (p24) show internal pull-up to Avdd, and Fig 10-14 (p32) leaves SHDN open.
enable_current is -: Table 7.5 only prints I(SHDN)=-10..-2.4 uA at V(SHDN)=0.4 V (shutdown/off); no on-state SHDN current is specified.
lockout uses internal POR (V(PORR)=3.54..4.2 V, V(PORHys)=110 mV, p6); block diagram (p16) shows 3.8V/3.7V. External UVLO pin thresholds are 1.18/1.2/1.23 V rising and 1.09/1.1/1.135 V falling (p6).
fast_delay takes first printed row (1.5 us at VIN-VOUT=2V, p8); Table 7.6 also gives 1.4 us (4.5-6V) and 220 ns (6-57V, VIN-VOUT>=2.6V). overload is breaker: regulates at I(OL) for tCL(dly)=512 ms then opens (p8, p20-21).
reverse_threshold copies printed V(IN)-V(OUT) = -71/-54/-40 mV (output 54 mV typ above input). TSD hysteresis is 10 C in Table 7.5 (p7) vs 13.5 C in text (p24).
TPS26620/1/2/3 lack output reverse polarity protection (input only); TPS26622/3 have fixed 38 V clamp (V(OVC) typ 37.5 V, p7). DRC0010J thermal pad has extensions to 3.4 mm along (main pad 2.4 mm, p44).
