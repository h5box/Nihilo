SLVSD91D covers both TPS562201 (ECO/pulse-skip, Iq typ 120 uA / max 200 uA) and TPS562208 (FCCM, Iq typ 350 uA / max 500 uA); plating-only orderable variants (.A, .B) are omitted per forms.md Section 2.
Transient ratings not in limits.csv: Abs Max SW -3.5 V to 21 V (10 ns), VBST -0.3 V to 27 V (10 ns); Rec Op SW -3.5 V to 20 V (10 ns), VBST -0.1 V to 26 V (10 ns), VBST(vs SW) -0.1 V to 5.5 V.
`feedback_voltage` uses the production-tested continuous-mode line (749/768/787 mV); Eco-mode line (VO=1.05 V, IO=10 mA) is 774 mV typ (not production tested).
`low_limit` (not `high_limit`) is filled because Section 6.3.4 p10 explicitly states OCL uses cycle-by-cycle valley current detection on the low-side FET.
`hiccup_wait` is `THICCUP_RE` = 10 ms (restart time after shutdown, p5 & p10); p5 also lists `THICCUP_WAIT` = 1.2 ms and p10 gives 256 us UVP delay.
`input_capacitor` combines p14 ("over 10 uF") for `least` and Fig 7-1 p12 (C1 + C2 = 2 x 10 uF = 20 uF; C3 = 0.1 uF optional/not installed) for `typical`.
Section 5.5 header reads "VFB VOLTAGE AND DISCHARGE RESISTANCE", but no discharge resistance specification row is printed in the table (`discharge_ohms=-`).
Section 5.4 p4 prints `RθJC(top)` = 42.3 C/W (no bottom thermal pad on DDC); `theta_jc_bottom` is `-`. p5 repeats 16.3 C/W as `ψJB`, while p4 lists `RθJB` = 16.3 C/W.
`ambient` (-40C..125C) comes from p26 Package Option Addendum (`Op temp`), since Sections 5.1/5.3/5.5 specify TJ.
`enable_open` is `off` based on Table 4-1 p3 ("must be pulled up to enable the device") and internal pulldown `REN` = 1500 kohm (typ) / `IEN` = 1 uA to GND on p5.
