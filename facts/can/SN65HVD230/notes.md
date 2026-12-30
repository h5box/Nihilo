Pad 5 (`Vref`, p5) is `power-out`: Section 7 defines it as a `VCC / 2 reference output pin` (Section 8.10 `Reference output voltage`, ±50 µA; Section 10.3.1 `Vref Voltage Reference`), matching `forms.md` `power-out` ("or reference").
Section 8.2 (p6) has no IEC 61000-4-2 ESD rating (`esd-bus` is `-`); HBM is ±16000 V on CANH/CANL/GND and ±4000 V on all pins (`esd-hbm` takes the lowest: 4000V); CDM is ±1000 V.
Section 8.1 (p5) lists a transient bus pulse rating of -25 V to 25 V through 100 Ω (Figure 24, 15 µs, 1% duty cycle); left out of `absolute` as non-continuous.
Section 8.1 (p5) has no AMR for Vref, RS, differential bus voltage, max junction temp, or watts (refers to Thermal Information); Section 8.3 (p6) gives VID -6 V to 6 V (recommended).
Misprint on p4 Device Comparison Table: TA reads `40°C to 85°C` (missing minus sign); p6 Section 8.3 and p36 addendum print `-40` to `85` °C.
Section 8.3 (p6) lists `D, R` for VIH (2 V min) and VIL (0.8 V max) although R is an output-only pin; `input_high`/`input_low` cover D and RS.
Section 8.5 (p7) gives dominant ICC with `No load` (not 60 Ω) and recessive CANH/CANL voltage referencing Figure 18 (60 Ω); `receiver_threshold` uses VIT+ (750 mV typ, 900 mV max), while VIT- is 500 mV min / 650 mV typ.
Figure 27 (p18) shows a 100 kΩ internal pull-up to VCC on D (`input_ohms`/`input_pull`); `input_current` is -30 µA min on D (30 uA max magnitude) and -450 to 0 µA on RS (450 uA max magnitude).
`operating` for CANH/CANL uses VI separately (-2.5 V to 7.5 V, p6); common-mode VIC (-2 V to 7 V) is in `common_range`.
Switching delays (`delay_dominant`/`delay_recessive`/`loop_delay`, p8) use high-speed mode (V(RS) = 0 V); `theta-ja` is 76.8 C/W for SN65HVD230 (101.5 C/W is for SN65HVD231/232).
