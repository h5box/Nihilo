SLVSEI2A (Rev A, May 2019); p25 addendum 10-Nov-2025, p29-30 DDC0006A 08/2024; `.A` lead-finish variants omitted.
SW `<10 ns` transient abs max is -3 V to 26 V (p4); BOOT-SW differential is -0.1..5.5 V operating and -0.3..6 V abs max (p4).
theta-ja is 119.1 C/W on JEDEC board (p4); note (3) gives ~62.4 C/W on TPS56339EVM. No PD (watts) rating is printed.
VREF is 0.790..0.814 V at TJ=25 C vs 0.782..0.822 V over -40..125 C (p5; sec 7.3.4 cites +/-2.5%).
EN has pull-up Ip=1.2 uA (IEN_INPUT at VEN=1.0 V, p5) plus hysteresis Ih=3.1 uA (IEN_HYS at VEN=1.5 V, p5); Eq. 3 uses Ip+Ih when on.
VIN_UVLO typ is 4.2 V rise / 3.7 V fall (p5, 500 mV diff), while sec 7.1 (p9) cites ~4.5 V start-up and sec 7.3.2 (p11) cites 510 mV hysteresis.
control is AECM (p11: clock turns HS on, emulated current ramp turns HS off), mapped to peak-current. THIC_WAIT UVP delay is 120 us; THIC_RE is 38 ms (p6).
input_capacitor: sec 8.2.2.5 (p18) recommends over 10 uF; example/Fig 17 uses 2x10 uF (20 uF typ) plus 0.1 uF bypass. output_capacitor is 2x22 uF at 3.3 V (p17).
