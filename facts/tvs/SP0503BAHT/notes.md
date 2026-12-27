`SP0503BAHTG` only is in `source.csv`: the other 7 listed orders use different cases, and the non-Green `SP0503BAHT` is only described by a key ("remove G").
Revision `March 20, 2012` is printed as a date with no document number or revision letter (printed pages 15-23, PDF pages 1-9).
No pin names are printed (page 1 shows 1-4 only, with pad 1 wide common anode = GND and 2-4 cathodes = IO1-IO3 per page 2 note 1).
`limits.csv`: no IPP (`peak-amps`), RthetaJA (`theta-ja`), or junction temperature (`junction`) is specified; `watts` is 0.225 W (ambient temp not stated).
`breakdown` (7.0/7.8/8.5 V at `it=1mA`) is printed as "Signal Clamp Voltage, Positive"; `forward` (-1.2/-0.8/-0.4 V at `if=10mA`) as "Signal Clamp Voltage, Negative" (signs kept).
No 10/1000us, 8/20us, or TLP `clamp` or `pulse_power` is given; page 2 gives MIL-STD-883 Method 3015 (HBM) ESD clamp +8 kV: 12 V typ, -8 kV: -8 V typ.
`dynamic_ohms` takes the first printed line (Forward Conduction, 1.0 ohm typ per rule 6d); Reverse Conduction (clamping direction) is 1.4 ohm typ.
`capacitance_curve` is `-` because page 2 table gives 30 pF typ at 2.5 V @ 1 MHz (curve stops at 5 V, below 5.5 V standoff).
`case.csv`: `tab_width` holds wide lead 1 (`b2` 0.76..0.89 mm); `lands.csv` used because pad 1 is wider and offset (`e1`=0.20 BSC; 1.70 vs 1.90 row pitch).
`lands.csv` uses midpoints of printed ranges (pad 1 width 1.00..1.20, pads 2-4 width 0.80..1.00, height 1.20..1.40 from 3.40..3.60 outer, 0.80..1.00 gap, 2.20 REF centers, 1.40 MAX).
