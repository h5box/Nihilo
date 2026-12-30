source.csv: .A lead-finish variants omitted per forms.md; Addendum dated 9-Dec-2025 (p.35); TPS630702 adds 200Ohm output discharge (p.3/p.7).
limits.csv absolute: L1 transient is -3V..25V and L2 transient is -3V..15V for t<10ns (p.4); VAUX is labeled AUX in AMR table.
limits.csv operating: VIN is 2.0V..16V once started (VOUT>=3.0V), 3.0V..16V for start-up (VOUT<3.0V, p.6).
values.csv inductor / input_capacitor / output_capacitor: taken from Section 7.3 Recommended Operating Conditions (p.4: 0.7/1.5/2.8 uH, 4.7/10 uF, 15/47/470 uF effective); Table 2 BOM (p.16) uses L=1.5uH, CIN=2x10uF+10uF, COUT=3x22uF+10uF; Table 3 (p.17) marks 47uF typical for 1.5uH.
values.csv softstart_time: buck mode 400us (first line, p.7); boost mode is 850us (VIN=3.0V, VOUT=3.3V, IOUT=250mA).
values.csv quiescent_current / output_current_own: typ from -40C..85C row (54uA / 5uA), max from widest -40C..125C row (133uA / 17uA, p.6).
values.csv shutdown_current: typ 2uA at VIN=5V, max 26uA over full range (12uA at VIN=5V, p.6).
values.csv feedback_voltage: 800mV typ on p.7 (accuracy -1%/+1% PWM, -1%/+3% PFM); TPS630701RNMR fixed 5.0V has same accuracy.
case.csv: lead_length is 0.3..0.5mm for perimeter pads 1-8,12-15; bar pads 9,11 are 1.05..1.25mm and pad 10 is 1.4..1.6mm (p.39).
lands.csv: top-view RNM0015A (p.40, 4222000/B 03/2020), origin at (PKG CL, SYMM CL); pads 7-8 and 12-13 are joined on copper as 0.75x0.6mm U-shapes centered at (0.525, +/-1.4), listed as individual 0.25x0.6mm legs at x=0.275 and 0.775; NSMD on 1-6/14-15, SMD on 7-13.
