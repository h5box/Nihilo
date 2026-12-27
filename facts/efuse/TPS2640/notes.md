Only TPS26400RHFR (VQFN-24-EP, RHF0024A) is listed; .A/G4 plating suffixes and HTSSOP (PWP) omitted per forms.md s2. Datasheet SLVSFQ6A (June 2021); addendum 9-Nov-2025, RHF0024A rev 4219064/A 04/2017.
CRITICAL: RTN (pin 15) and PowerPad EP must NOT connect to GND (pin 17) — p.26 warns shorting RTN to GND disables reverse polarity protection and permanently damages the IC; both are marked analog.
limits.csv: [IN,OUT,nFLT,UVLO,nSHDN] and [OVP,dVdT,ILIM,IMON,MODE] abs max are to RTN (not GND); IN/IN-OUT 10ms transient is -55..55V at 25C; IN operating in 7.3 is -42..42V (7.5 active supply 4.2..42V).
nFLT max=10mA from abs max (p.5/p.32); R(FLT) is tested at 5mA (no VOL row). limit_constant=12000V from Eq.3 IOL=12/RILIM(kohm); RILIM=SHORT max 0.095A (p.7).
fast_trip is printed as formula 1.87*I(OL)+0.015 A (p.8/p.24; block diagram says 1.8x), so left - per rule 5.
overload=breaker matches default MODE=Open (p.3); MODE=RTN gives active current limit with auto-retry, MODE=402kohm to RTN gives current limit with latch-off. retry_time=512ms (TSD); CB retry is 540ms (tCB(dly)=4ms).
overvoltage_rise/fall take factory-set V(IN_OVP) (OVP=0V); OVP pin thresholds are 1.17/1.19/1.225V rising and 1.085/1.1/1.125V falling. p.8 GAIN(IMON) typ is 78.28uA/A (p.26 text says 78.4uA/A).
reverse_threshold copied as printed VIN-VOUT falling (-15/-10/-5 mV, meaning VOUT 10mV typ above VIN); V(FWDTH) rising is 85/96/110 mV.
enable (nSHDN): table gives falling V(SHUTF)=0.55/0.76/0.94V (Fig.9-18 shows 0.84V rising, p.26 says >=1V); internal pull-up gives V(SHDN)=2/2.7/3.4V at 0.1uA (no ohm value; open not explicitly stated).
lockout uses internal POR V(PORR)/V(PORHys); UVLO pin=0V factory set is 14.25/14.9/15.75V rise, 13.25/13.8/14.75V fall (pin 1.175/1.19/1.225V rise, 1.08/1.1/1.125V fall). RHF0024A land_centres is 3.8mm across (4.8mm along).
