Package is TI DRV0006A (WSON-6, drawing 4222173/D 09/2026, p.28-29); addendum dated 31-Oct-2025.
Abs max: voltage from IN to OUT is -7 V to 20 V; continuous nFAULT sink is 25 mA (rec. op. 10 mA); ILM source 150 uA (p.3-4).
shutdown_current at VIN=20 V is 1000 uA typ / 1700 uA max (p.5); quiescent_current with RILIM=150 kOhm is 134/190 uA (p.5).
Equation 1 (p.16) is IOSnom(mA) = 98322 V / RILIM^1.003 kOhm (not I = K/R), so limit_constant is -.
fast_delay is t(IOS) = 3.5 us typ (p.6, ref. only), which momentarily disables the FET before regulating to IOS (p.12).
t(OVLO_off_delay) is 0.6 us typ (p.6, ref. only) for OVLO turnoff, not current limit.
overvoltage_rise is V(OVLO) (p.5); OVLO hysteresis is 70 mV typ (ref. only), no separate falling threshold printed.
Reverse blocking applies when disabled (IREV = 3 uA typ / 5 uA max at VOUT=6.5 V, VIN=VEN=0 V, p.5, p.10).
enable_rise/enable_fall used because turn-on (1.9 V) is under MAX and turn-off (0.6 V) is under MIN (p.4); hysteresis 330 mV typ.
shutdown_temperature is OTSD2 = 155 C min (p.5); OTSD1 (only in current limit) is 135 C min; hysteresis 20 C typ (ref. only).
