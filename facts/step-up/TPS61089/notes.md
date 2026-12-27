Dates differ across the PDF: cover SLVSD38C is November 2015, revised August 2021; Package Option Addendum (p26) is 31-Oct-2025; package/land drawings 4222143/A (p27-29) are 08/2015.
source.csv omits .A plating variants (TPS61089RNRR.A, TPS61089RNRT.A) on p26; TPS610891RNR (forced PWM, p3 Table 5) is Product Preview and not in the addendum.
Table 7.5 (p6) differs from 8.3.1 text (p10) on UVLO: Table 7.5 lists falling 2.4 V typ / 2.5 V max and rising 2.7 V max (200 mV hyst), while 8.3.1 says 2.5 V typ falling and 2.7 V rising.
VEN_H (1.2 V) is under MAX and VEN_L (0.4 V) is under MIN on p6, entered as enable_rise/enable_fall; EN has an 800 kohm internal pulldown (p6, p9), open-pin behavior not stated in text.
Table 7.5 (p6) also lists fSW=2000 kHz typ (RFSW=46.4 kohm; range 200 kHz..2.2 MHz, p1/p10), ILIM=9.0/10/11 A (RILIM=100 kohm), and PFM VREF=1.224 V typ.
No continuous output current is in Table 7.3 (7 A on p1 is switch current); IQ/ISD on p6 hold for VIN=2.7..5.5 V, TJ<=85 C; ESD CDM is ±500 V (p5); power_gm not printed (Rsense=0.08 ohm, Eq. 11 p17).
inductor/input_capacitor/output_capacitor use Table 7.3 effective values (p5); Fig. 9-1 typical app (p13, 3..4.35 V to 9 V/2 A) uses L1=1.8 uH, C1=22 uF, C2=3x22 uF.
RNR0011A (p27-28) has no separate EP; body is 2.4..2.6 x 1.9..2.1 mm; besides 8 NSMD side pads (0.25..0.45 x 0.2..0.3 mm, land 0.55 x 0.25 mm), pads 5/6 are 0.3..0.4 x 0.7..0.9 mm (pitch 0.7 mm, mask opening 0.35 x 1 mm) and pad 11 (SW) is 0.9..1.1 x 0.7..0.9 mm (U-shaped mask opening 1 x 1 mm, 0.2 mm via 1 mm from PKG CL), with 0.05 mm min SMD overlap.
In shutdown, VIN passes to VOUT via the high-side FET body diode (p10 8.3.2); ambient uses p26 Op temp (-40..125 C) because 7.3/7.5 specify TJ rather than TA.
