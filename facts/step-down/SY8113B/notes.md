Document is Silergy application note AN_SY8113B Rev.0.1 served by LCSC (C78989); no date is printed and pages carry a confidential watermark with a blank recipient.
EN Rising Threshold (VENH) gives only MIN 1.5 V and EN Falling Threshold (VENL) only MAX 0.4 V, so per forms.md section 9 they are entered as enable_high and enable_low (the red watermark touches 1.5 on p3).
Input UVLO Threshold (VUVLO) gives MAX 4.5 V without stating rising or falling; entered as lockout_rise because min recommended VIN is 4.5 V (hysteresis 0.3 V typ).
FB Input Current (IFB) prints -50 to 50 nA at VFB=3.3V; entered unsigned as most 50 nA per forms.md section 1 rule 9.
Soft-start Time prints unit uS (capital S) for 800; entered as us (matches p6 startup ramp of ~800 us).
Thermal resistance theta-JC is 11.2 C/W (p2), measured at Pin 2 (GND, p3 Note 2) with no exposed pad, so theta_jc_bottom is left -.
control is - because the document says "Instant PWM architecture" (p1) and "proprietary PWM control" (p7) without naming peak-current, valley-current, on-time, or voltage control.
overload is limit (p7 cycle-by-cycle current limiting); p6 short-circuit waveforms show IL held continuously near ~1.8 A during the short (below the 3 A load) with auto-recovery on removal, not hiccup or latch.
inductor (2.2 uH) and output_capacitor (47 uF) at vout=1.2V come from p3 EC test conditions (no recommended-parts table; p7 gives an inductor formula with DCR<50 mohm and recommends >22 uF X5R+ COUT). input_capacitor combines p2 pin 5 "at least 1uF" (least) and p7 "10uF ... recommended" (typical).
Package is named TSOT23-6 (p1, p10), TSOT23-6(FC) (p2), and TSOT23-6L (FC) (p9); p9 notes contain the typo "don't not include mold flash & metal burr".
