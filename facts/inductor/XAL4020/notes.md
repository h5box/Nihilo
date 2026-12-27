Document is printed as Document 806-1 through 806-4 (Revised 02/25/26), with no separate revision letter or number.
Table lists XAL4020-*ME_ without the packaging code (note 1: C = 7" reel, 1000 pcs per p.4; D = 13" reel, 3500 pcs; B = less than full reel, being eliminated; T/S special-order terminations); the only full part number printed is XAL4040-153MEC (4.1 mm case, excluded), so source.csv contains only the two listed order numbers.
amps uses the 40 C rise Irms column (5.5A for -222, 9.6A for -102), matching Ambient temperature (-40C to +125C with 40C rise Irms) and AEC-Q200 +125C; the 20 C rise Irms column also prints 4.0A (-222) and 6.7A (-102).
Footnote 6 warns Irms is for reference only (from 25 C ambient, dependent on PCB/airflow) and not an absolute maximum rating; footnote 7 notes 60 V operating voltage varies by part number and may be higher.
Maximum part temperature is +165C (ambient + temp rise); storage temperature is -55C to +165C for the component and -55C to +80C for tape and reel packaging.
Bottom terminals are inset under the 4.0 x 4.0 mm body (0.82 +/- 0.05 mm foot length, 1.57 +/- 0.25 mm inner gap; overall outer terminal span is not printed, so span records the body 3.7..4.3 mm per forms.md).
Height max is 2.1 mm for XAL4020 (-221 to -222); p.4 footnote notes optional tin-lead and tin-silver-copper terminations are measured mounted and can be 0.13 mm taller before mounting.
The top bar marks terminal direction and the start (short) lead (connect high dv/dt here for lowest EMI); no pad numbers are printed, so pins.csv assigns 1=A, 2=B (both passive).
No lands.csv is needed (two symmetric rectangular pads recorded in case.csv); datasheet notes 0.17-0.18 g weight and L/ESR curves on p.2-4.
