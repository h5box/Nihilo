DRV8872DDAR.A and DRV8872DDAR.B on p18 omitted per forms.md section 2 (.A/.B lead-finish suffixes; same DDA 8-pin, 2500 reel, -40C to 125C).
ISEN (pad 7) AMR is -0.5..1V with transients of +-1V for <25ns acceptable (p3 note 2). Thermal pad EP connects to ground (p3).
both_ohms is - because Table 6.5 (p5) lists high-side (307 typ, 360 max mohm) and low-side (258 typ, 320 max mohm) separately; p1 headline mentions 565 mohm typical (HS + LS).
phase_forward is - because DRV8872 uses IN1/IN2 PWM inputs rather than a PH/DIR pin (IN1=1 IN2=0 drives OUT1->OUT2, Table 1 p8). mirror_ratio and sense_gain are - (no IPROPI pin; fixed internal VTRIP=0.35V).
pwm_most is 200kHz from Table 6.3 (p4; note 1: >=800ns min pulse, 16%-84% duty at 200kHz), whereas p7 overview text mentions 0 to 100kHz.
Table 6.5 lists VHYS=0.5V typ alongside VIL=0.5V max and VIH=1.5V min; filled input_high/input_low per forms.md section 9 and left input_rise/input_fall as -.
input_current records IIH (33uA typ, 100uA max at VIN=3.3V, p5); IIL is -1..1uA at VIN=0V.
On p25 (DDA0008B land pattern), land_below_across=2.95mm and land_below_along=4.9mm are the outer copper dimensions (NOTE 9), not the solder mask openings (2.71mm x 3.4mm).
On p24, TYP is printed beside 6.2 / 5.8 span; entered as least=5.8, most=6.2mm. No standalone watts rating or explicit shutdown_release number is printed.
