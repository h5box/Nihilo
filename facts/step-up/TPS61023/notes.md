SW pin transient absolute maximum ratings (p.4): -0.7 V to 8 V for 10 ns spikes, -0.7 V to 9 V for 1 ns spikes; continuous limit is -0.3 V to 7 V.
output_voltage is adjustable (2.2 V to 5.5 V) via external R1/R2 divider; feedback_voltage uses PWM mode (580/595/610 mV), while PFM mode is 585 mV min / 601 mV typ (p.5).
Switching frequency is 1.0 MHz typ for VIN > 1.5 V (table default VIN=3.6 V) and decreases gradually down to 0.5 MHz typ at VIN <= 1.0 V (p.5, p.9).
shutdown_current is into VIN and SW (0.1/0.2 uA at 25 C); leakage into VOUT when disabled (VIN=VSW=0 V, VOUT=5.5 V, TJ=25 C) is 1 uA typ / 3 uA max (p.5).
inductor, input_capacitor, and output_capacitor use p.4 Recommended Operating Conditions nominal effective values (L: 0.37..2.9 uH, nom 1.0 uH; CIN: >=1.0 uF, nom 4.7 uF; COUT: 4..1000 uF, nom 10 uF). Fig 8-1 typical application (p.12) uses L1=1 uH, C1=10 uF, C2=2x22 uF (44 uF nominal ceramic).
EN thresholds use enable_rise/enable_fall because VEN_H (1.2 V) is listed under MAX (p.5). No EN open-pin state, internal pull resistor, or input current is specified.
RthetaJC is 55.7 C/W (p.4, standard DRL); omitted from theta_jc_bottom because SOT563 has no exposed thermal pad. EVM RthetaJA is 91.4 C/W (4-layer, 2 oz Cu, 50x38 mm).
watts is not printed as a standalone 25 C value; p.19 gives PD(max) = (125 - TA)/RthetaJA.
Package drawing DRL0006A (4223266/F, p.25) gives bottom terminal length 0.2..0.4 mm (lead_length) and top-view protrusion beyond the body of 0.1..0.3 mm.
Output short-circuit pre-charge current limit is 200/350 mA for VOUT < 0.4 V (VIN = 1.8..5.5 V) and 750/1200 mA at VOUT = 2.15 V (VIN = 2.4 V) (p.5).
