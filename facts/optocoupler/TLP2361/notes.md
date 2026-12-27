Datasheet (Rev.5.0, 2015-11-02, LCSC C107626) titles base part TLP2361 with no ordering table or document number; TLP2361(V4-TPL,E(O appears on p12 only as an Option (V4) naming example (TPL = tape type, E = RoHS compatible; no reel count printed).
Package SO6 (Toshiba 11-4L1S) has 5 physical leads (1, 3, 4, 5, 6; pin 2 absent, bottom row pads 1 and 3 spaced 2.54 mm). `height` is left `-` because p15 prints body thickness 2.1+-0.1 mm and standoff 0.1 mm separately without an overall seated height (sum 2.2 mm nominal).
`watts` is left `-` because p3 prints separate ratings PD=20 mW (input) and PO=20 mW (output), no whole-part total (both derate -0.5 mW/C at Ta>=110 C; IF derates -0.13 mA/C at Ta>=110 C).
`max` for VO uses abs max continuous IO=10 mA (p3); VOL/VOH are tested up to 3.2 mA (VOL max 0.1 V at 20 uA, 0.4 V at 3.2 mA, p4). Recommended IF(ON) is 2..6 mA (p3); IFHL max is 1.3 mA (-40..105 C) and 1.6 mA (-40..125 C, p4).
Inverting totem-pole output: `delay_on` uses tpHL (IF 0->2 mA, 49/80 ns) and `delay_off` uses tpLH (IF 2->0 mA, 39/80 ns); `rise_time`/`fall_time` use `rl=-` (push-pull with input RT=1.68 kohm, CL=15 pF, p5).
`light_curve` (Fig. 12.2.1, p7) ends at 10 mA (abs max IF), so `if=20mA` is omitted.
EN60747-5-5 Option (V4) (p12-13) specifies VIORM=707 Vpeak and fault safety limits Isi=250 mA, Pso=400 mW, Ts=150 C; listed TLP2361(TPL,E lacks V4 (p1 Note 1), so `working_voltage` is `-`.
A 0.1 uF bypass capacitor is required between pins 6 (VCC) and 4 (GND) within 1 cm (p3). No `junction` (Tj) or `esd-hbm` rating is printed.
