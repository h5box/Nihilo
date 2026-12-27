Source: FS312F-G-DS-12_EN.pdf (Rev. 1.2, May 2014; rev history 2014/05/22), official Fortune Semiconductor site (ic-fortune.com).
full typo on p.3: General Description says ±50mV overcharge accuracy, contradicting Features/Ordering Info (4.25V ± 25mV), p.4 (4.250±0.025), and p.7 table (4.225/4.25/4.275 V); used p.7.
empty_delay contradiction on p.8: text says default is 10ms, contradicting p.7 table (40 typ / 100 max ms); used p.7.
empty_current (IPD): p.3 Features says 0.1uA, p.7 table puts 0.1 uA under Max only (typical=-, most=0.1).
charge_trip/charge_delay: -; p.7 VCHA (-1.2/-0.7/-0.2 V) is charger detection after overdischarge (called VCH on p.8/10/11, colliding with OC high VCH on p.7), not charge overcurrent protection.
flat_charging: no per forms.md rule 5 (0 V battery charging is not mentioned in the datasheet).
limits.csv: no operating VCC range in PDF (p.6 only gives AMR GND-0.3 to GND+10 V, footnote * missing; webpage mentions 1.5~9.0 V but not used). No watts, theta-ja, junction, esd-hbm, or OD/OC max current.
OC/CS AMR lower limit is VCC-24V (relative to VCC, not GND), so absolute is -,- and over-supply stores only the +0.3V upper limit per forms.md.
TD (pin 4, test pin to reduce delay time, pulled down to VSS inside, open in typical circuit) classified as input; no AMR entry for TD.
case.csv p.13 table omits unit header (mm implied) and has no land pattern; L1 (0.30/0.45/0.60) is the foot length from gauge plane to tip, L (0.60 REF) is body-to-tip. No packing qty listed.
