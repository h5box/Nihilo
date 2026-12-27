source.csv omits `.A`/`G4` plating variants (p.38-39). TPS26620-23 lack output reverse-polarity protection (not an efuse item); TPS26622/23 clamp_voltage is 37.5 V typ in S7.5 (p.6, "38 V" in p.4 table).
limits.csv: IN-OUT 10 ms transient is -70..70 V; OUT min is -(60-VIN) (TPS26624/25, formula -> `-`); RTN to GND is -60..0.3 V; `[IN, OUT, nFLT, nSHDN]` (-0.3..62 V) and `[UVLO, OVP, dVdT, ILIM]` (-0.3..5 V) are rated to RTN (p.5), entered as `over-supply` with `counts_from=RTN`.
TPS26624DRCR latches off on overload/TSD; TPS26625DRCR auto-retries after 512 ms (p.4, p.7, p.8, p.21).
overload regulates at I_OL for t_CL(dly)=512 ms then opens (`breaker`, p.8, p.20-21).
limit_constant=6636 V from Eq. 3 I_OL=6.636/R_ILIM with R_ILIM in kohm (p.20).
fast_delay uses 1.5 us (first printed row in S7.6 p.8, VIN-VOUT=2 V, per Rule 6d); S7.6 also lists 1.4 us (4.5-6 V) and 220 ns (6-57 V, VIN-VOUT>=2.6 V, cited in S9.3.5.2 p.21).
reverse_threshold records printed V_IN-V_OUT falling values (-71/-54/-40 mV, p.7); slope_open is 0.664 ms to 23.9 V (p.8; p.18 cites 24 V/660 us).
enable_open=on (nSHDN unconnected in Fig. 10-14 p.32; internal R_pu to AVdd in Fig. 9-15/16 p.24); enable_current drops minus signs from I_SHDN (-10/-2.4 uA, p.6).
lockout uses internal supply POR (3.54/3.73/4.2 V, 110 mV hyst, p.6; p.16 block diagram rounds to 3.8/3.7 V). External UVLO pin is 1.18/1.2/1.23 V rise, 1.09/1.1/1.135 V fall.
TSD hysteresis is 10 C in S7.5 (p.7) vs 13.5 C in S9.3.9 (p.24). DRC0010J EP land (p.44) has 2.4 mm main body plus thermal tabs totaling 3.4 mm.
