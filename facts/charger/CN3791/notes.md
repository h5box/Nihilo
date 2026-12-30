Source: www.consonance-elec.com reset the connection (HTTP/2 CANCEL, then HTTP/1.1 reset), so the English Rev.1.0 PDF (DSE-CN3791.doc, 11 pp, no printed date/doc number) was fetched from laskakit.cz.
Comparison with LCSC Chinese Rev 1.0 (DSC-CN3791.doc): EN differs on V_REG max 4.247V (CN 4.242V), V_UVLO typ/max 3.8/4.4V (CN 3.6/4.1V), I_LK1/2 test voltage 25V (CN 28V).
charge_voltage: 4.247V max (p4) copied verbatim per rule 1.11; likely a misprint for 4.242V (4.2V + 1%, p1 states 4.2V +/- 1%).
lockout_rise/lockout_fall: p4 gives one V_UVLO row (3.1/3.8/4.4V, no hysteresis); p5 states charging starts above V_UVLO and p6 says charger stays off if VCC falls below 3.8V typ, so both use V_UVLO.
pins.csv: VG is power-out (internal gate-drive regulator rail); BAT is analog (current-sense negative input on this external-MOSFET controller, ~10-15uA); DRV is passive (MOSFET gate drive).
limits.csv: VG has both 30V to GND and -8V to VCC+0.3V (over-supply 0.3V from VCC; -8V is relative to VCC). max on nCHRG/nDONE is 7mA (least of I_CHRG/I_DONE at 1V, p4).
values.csv: status_low is - (V_CHRG=V_DONE=1V is a test condition, not guaranteed VOL max). standby_current is I_BAT1 (10/15uA, termination, V_BAT=3.7V); battery_drain is I_BAT2 (15uA max, sleep, V_BAT=3.7V; p9 notes ~30uA at 4.2V without D1).
input_capacitor/output_capacitor are -: p8 gives parallel combos with ranges (in: electrolytic + 1..10uF + 47nF..1uF; out: 10uF electrolytic + 1..10uF; typo says "input" under Output Capacitors).
p5 text says charging begins when MPPT > 1.23V, contradicting p4 V_MPPT 1.18/1.205/1.23V. No watts, theta-ja, junction, esd-hbm, thermal shutdown, or land pattern printed.
