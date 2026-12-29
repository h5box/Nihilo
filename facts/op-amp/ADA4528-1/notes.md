1. Used official ADI datasheet Rev. C (9/2012, D09437-0-9/12(C)) from stock.onelec.ru; analog.com, mouser.com, farnell.com, and conrad.ru (hosting Rev. F, 8/2017) timed out or dropped HTTP/2; search snippets indicate Rev. D–F changed LFCSP drawings only.
2. Ordering Guide (p. 23) prints no packing quantities (packing = -); ADA4528-1ACPZ-* (LFCSP-8 CP-8-12) and dual ADA4528-2ARMZ-* in the same datasheet are excluded.
3. Table 6 (p. 8) labels pins 1, 5, 8 NIC (No Internal Connection); recorded as NC per forms.md section 3. `counts_from` combines `pin=+IN/-IN` because `facts.py` strips a leading `-` from a single `pin=-IN`.
4. Table 4 (p. 7) gives Supply Voltage 6 V, Input Voltage ±VSY ± 0.3 V (with 10 mA clamp current limit), Differential Input Voltage ±VSY, and Output Short-Circuit Duration Indefinite; no watts, amps, or ESD HBM rating is given.
5. values.csv takes the first printed table (Table 2, VSY = 2.5 V, p. 3). At VSY = 5 V (Table 3, p. 5): IB 90/200 pA (300 pA max full temp), GBP 3.4 MHz, SR 0.5 V/us, ISC ±40 mA, ISY 1.5/1.8/2.2 mA, VOL (10 kohm) 20 mV max full temp, VOH (10 kohm) 4.98 V min full temp.
6. Table 5 (p. 7) lists θJC = 45 C/W for RM-8, not entered in theta_jc_bottom because MSOP-8 has no exposed pad.
7. Table 2/3 print closed-loop ZOUT = 0.1 ohm (1 kHz, AV = +10), not open-loop output resistance, so output_ohms is -.
8. No recommended PCB land pattern is printed (land_* = -); no numeric max capacitive load at gain 1 is given (overshoot curves only, Figs. 39 & 42, p. 15).
