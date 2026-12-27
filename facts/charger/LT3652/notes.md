Document is Linear Technology 3652fe (REV E, 12/15, copyright 2010 on p26); Analog Devices acquired Linear Technology.
Order Info (p2) lists -40C..125C for all parts, but Note 2 (p4) says LT3652EDD is guaranteed 0C..125C junction (-40C..125C assured by design), while LT3652IDD is guaranteed -40C..125C; Note 2 does not name EMSE/IMSE, and no #PBF/#TRPBF reel/tube quantity is given (only #TRMPBF=500 suffix).
Abs max (p2) also lists BAT-SENSE = -0.5V to +0.5V (differential, omitted from one-sided over-supply); pin operating ranges include BOOST 0V..8.5V rel. SW (p8/p12) and VIN min = VBAT(FLT)+0.75V / start = VBAT(FLT)+3.3V when VBAT(FLT)>4.2V (p3 Note 4, p13).
Buck charger power exits via SW->inductor->RSENSE while BAT monitors the cell (set as power-out) and SENSE monitors RSENSE (set as analog); no separate system load pin (feeds_system=no).
Float voltage is resistor-adjustable up to 14.4V via VFB=3.3V (3.282..3.318V @25C, 3.26..3.34V full temp, p3); multi-chemistry so cells=-.
Precondition uses VFB(PRE)=2.3V (70% of float, p10/p20; 70mV hyst, p3) and VSENSE(PRE)=15mV (15%, p3/p10); C/10 uses VSENSE(C/10)=7.5/10/12.5mV (p3, ±2.5% accuracy p1); recharge ΔVRECHARGE=82.5mV (2.5% below float, p3/p7; 97.5% p19).
pass_ohms=0.175 ohm (p8); VSW(ON)=350mV typ @ ISW=2A (p3) omitted from dropout.
timer=10800s (printed 3 hr, ±10% accuracy, precondition timeout 22.5 min, CTIMER=0.68uF, p4); nSHDN hyst=120mV (p3) and ISHDN printed as -10nA (unsigned 10nA per rules).
Thermal foldback starts approaching 125C (no separate TSD trip; enters standby if C/10 mode drops below C/10, p21); no ESD/HBM, watts, or θJB printed; CBAT=10uF ceramic required (plus 100uF bulk if load runs with battery disconnected, p13).
DFN-12 (p23) exposed pad land tolerances (±0.05) differ from package drawing (±0.10); MSOP-12-EP (p24) land_outer=5.10 MIN and lead_width=0.22..0.38.
