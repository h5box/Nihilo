SLVSFC9C covers TPS259470/2/4 in A (auto-retry) and L (latch-off) variants, all in VQFN-HR-10 (RPW); .A/.B variants omitted. Pins 2/3/4 differ: 474=OVLO/PG/PGTH, 470=OVLO/AUXOFF/nFLT, 472=OVCSEL/PG/PGTH.
Abs max IN min is max(-15, VOUT-21) (-40..125C) or max(-15, VOUT-22) (-10..125C), recorded as -15V (matches p1); OUT max is min(28, VIN+21) or min(28, VIN+22), recorded as 28V + over-supply 21V from IN. DVDT/ILM/ITIMER/OVCSEL/TJ are internally limited.
Rec op ITIMER capacitor rating min 4V and dVdt capacitor rating VIN+5V (p8) omitted from pin operating limits. For TPS259472, VIN must stay <= selected OVC threshold. PG/AUXOFF max uses unpowered VPGD test IPG=242uA (MAX 1V, p10; weak 26uA); nFLT lists only RFLT=12.3 ohm.
RthetaJA (p8) is 74.5 C/W on JEDEC 4-layer 2s2p (no vias) vs 41.7 C/W on custom 4-layer 2s2p (8 vias). Only PsiJB (27.6 JEDEC / 20 custom) is printed, so theta_jb is -.
Disabled-state IQ(OFF) (VSD(F)<VEN<VUVLO(F)) is 73/130 uA; shutdown ISD (VEN<VSD(F)) is 4.4/28.7 uA. Fixed fast-trip IFT is 22.2 A (500 ns); scalable ISCGain is 201% (tSC=500 ns).
TPS259472 clamp VCLAMP (IOUT=10mA): 3.2/3.82/4.2V (GND, listed), 5.0/5.68/6.12V (Open), 13.0/13.79/14.6V (390k). VOVC thresholds: 3.65/3.88/4.1V, 5.25/5.74/6.2V, 13.2/13.85/14.5V.
dVdt formula (Eq. 4, p30): CdVdt(pF)=2000/SR(V/ms); no dimensionless gain printed. SR_ON with CdVdt=Open (p11): 12.14 V/ms (2.7V, listed first), 28.1 V/ms (12V), 44.78 V/ms (23V).
Reverse blocking exit VFWDTH is 83/104.1/125 mV; entry VREVTH is -36.45/-29.3/-22.3 mV. EN/UVLO pin must not float (no open state defined); VSD(F) is 0.45/0.74V.
RPW0010A (p72): pitch is 0.45 mm (pins 2-3, 8-9) and 0.475 mm (outer steps); lead_width 0.2..0.3 mm (pins 2/3/8/9), corner/power pads 0.25..0.35 mm.
lands.csv (p73, top view, center at PKG CL): corner pads 1/4/7/10 are L-shaped (0.6x0.3 horizontal arm + 0.25x0.65 vertical leg); entries give their bounding box (0.6x0.65 centered at ±0.9, ±0.875).
